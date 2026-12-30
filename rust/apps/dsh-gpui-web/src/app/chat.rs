//! Conversation chrome from the oracle `ConversationRoot`, `UserMessage`,
//! `TurnProcess`, `MessageActions` and `StatsPills` views: the session header,
//! user bubbles, the per-turn disclosure, assistant replies with their action
//! row, and the stats pills below the docked composer.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    io::Cursor,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use dsh_client_ui_core::chat::format::{
    format_cache_hit_percent, format_message_clock, format_run_duration, format_tokens,
    format_tokens_per_second,
};
use dsh_client_ui_core::conversation::browser::{
    DroppedTurnBoundary, TranscriptProjection, TranscriptRow, TranscriptRowContent, TranscriptRowKind,
};
use dsh_client_ui_core::conversation::{CommandCompaction, ConversationNode};
use dsh_client_ui_core::interaction::question_reply_values;
use dsh_client_ui_goal::units::u141a::{GoalCommandInputGeometry, goal_command_input_view};
use dsh_client_ui_primitives::units::u129a::{FileTypeIcon, FileTypeKind};
use dsh_ui_prelude::morph::morph;
use dsh_ui_prelude::{
    ActiveTheme, Catalog, Locale, Localize,
    components::{tooltip_entrance, truncated},
    icons::icon,
    locale::ns,
    metrics::{conversation as conv, radius},
};
use gpui::{
    AnimationExt, AnyElement, App, ClickEvent, FontWeight, Hsla, IntoElement, ParentElement,
    SharedString, Styled, WeakEntity, Window, div, prelude::*, px,
};
use image::AnimationDecoder as _;
use serde::Deserialize;

use super::claude_context::{ClaudeContext, Sizes};
use super::flight;
use super::Hero;
use super::live_mark::{Moves, live_mark};
use super::activity::{
    self, Activity, ChangedFile, LiveTitle, PresentedFile, Step, StepKind, SubmittedPlan, Trigger,
    TurnUsage,
};
use super::message_images::{Attached, from_blocks};
use super::program_call;
use super::steps::{Member, Seat};
use dsh_client_ui_conversation::units::u117c::PopoverViewport;
use dsh_client_ui_conversation::units::u117c::context_meter::{
    ContextBreakdown, ContextMeterDispatch, ContextMeterGesture, ContextMeterState,
    ContextPressureProjection, context_ring, render_context_meter_with,
};
use dsh_client_ui_settings_general::units::u158b::general_controls::TranscriptViewMode;
use dsh_ui_prelude::hint::{Side, hint};

/// Conversation-facing General settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct ChatPrefs {
    pub(super) detail: TranscriptViewMode,
    /// Keep the newest finished turn open until the next message.
    pub(super) collapse_on_next_input: bool,
    /// Collapsed turns keep only their final reply visible.
    pub(super) final_reply_only: bool,
    /// Conversation content font size in pixels.
    pub(super) font_size: f32,
    pub(super) compact_usage: bool,
}

impl Default for ChatPrefs {
    fn default() -> Self {
        Self {
            detail: TranscriptViewMode::Detailed,
            collapse_on_next_input: false,
            final_reply_only: false,
            font_size: 14.0,
            compact_usage: false,
        }
    }
}

impl ChatPrefs {
    /// A finished turn folds its work behind "Completed in".
    fn folds_turns(self) -> bool {
        self.detail != TranscriptViewMode::Verbose
    }

    /// Running group titles name the command, path or thought.
    fn live_detail(self) -> bool {
        matches!(
            self.detail,
            TranscriptViewMode::Standard | TranscriptViewMode::Detailed
        )
    }

    fn group_steps(self, closed: bool, latest: bool) -> bool {
        match self.detail {
            TranscriptViewMode::Compact | TranscriptViewMode::Standard => true,
            TranscriptViewMode::Detailed => closed && !(self.collapse_on_next_input && latest),
            TranscriptViewMode::Verbose => false,
        }
    }
}

/// Oracle `.header` height: 10px top padding, a 30px title row, and the tabs.
pub(super) const HEADER_HEIGHT: f32 = 76.0;
const ACTION_BUTTON: f32 = 28.0;
const ACTION_MARK: f32 = 16.0;

/// The width of a button in the rows below a message, whose marks stand
/// `(width - ACTION_MARK) / 2` from its sides.
fn action_width() -> f32 {
    dsh_ui_prelude::touch::pick(ACTION_BUTTON, 34.0)
}
const SHORT_FIGURES_BELOW: f32 = 600.0;

/// One rendered transcript item. Each variant is one `ListState` row, so a
/// streamed reply re-measures only its own row.
#[derive(Clone, PartialEq)]
pub(super) enum ChatLine {
    GoalCommandInput(SharedString),
    Command {
        key: String,
        node: CommandNode,
        expanded: bool,
    },
    Compact {
        key: String,
        marker: CommandCompaction,
        fallback: Option<String>,
        expanded: bool,
    },
    User {
        key: String,
        text: SharedString,
        attached: Rc<[Attached]>,
        time: Option<i64>,
        /// A later user message exists: the actions reveal on hover only.
        earlier: bool,
        steering: Option<activity::Steering>,
        /// Steered, but not read by the agent yet.
        waiting: bool,
        /// Gap above, where the row before it decides.
        gap: Option<f32>,
    },
    Disclosure {
        key: String,
        /// `expanded` entry a click flips.
        toggle: String,
        duration_ms: u64,
        expanded: bool,
        /// Folding changes what is shown; otherwise the row is a plain label.
        foldable: bool,
        /// The turn ended in an error: "Failed", always open, no chevron.
        failed: bool,
        stopped: bool,
    },
    /// One `llm/retry` chain (`ModelRetryItem`).
    Retry {
        key: String,
        top: f32,
        notice: activity::Notice,
        expanded: bool,
        /// Beside step-group headers, whose type size the row uses.
        grouped: bool,
    },
    /// Persistent failure row of a turn that ended in an error.
    TurnError {
        key: String,
        code: Option<String>,
        message: SharedString,
    },
    /// Output-token cap reached.
    MaxTokens {
        key: String,
    },
    /// One process step (Think, Bash, Read, …) from the turn activity.
    Step {
        top: f32,
        member: Member,
    },
    /// Questions the user answered, with each answer.
    Answers {
        key: String,
        top: f32,
        answers: activity::Answers,
    },
    /// Recorded non-human message that began the turn.
    Trigger {
        key: String,
        trigger: Trigger,
        expanded: bool,
        /// Set on the first row, and after a closed turn's empty tail.
        gap: f32,
    },
    /// Divider after the history a forked session inherited.
    Inherited {
        key: String,
    },
    /// File cards a successful `present` call declared.
    Presented {
        key: String,
        files: Vec<PresentedFile>,
        /// Whether the fold past four cards is open.
        all: bool,
        host: super::presented::HostState,
        views: Vec<super::presented::FileView>,
        /// Stands under another card of the turn.
        after_card: bool,
    },
    Plans {
        plans: Vec<SubmittedPlan>,
        after_card: bool,
    },
    /// Consecutive steps under one title ("Ran commands, read files").
    Summary {
        key: String,
        /// Durable work covered by the header, even while its members are hidden.
        history_span: Option<(i64, i64)>,
        top: f32,
        kinds: Vec<StepKind>,
        /// Present while the group may still grow.
        live: Option<LiveTitle>,
        expanded: bool,
        /// Rows of an open group.
        members: Vec<Member>,
    },
    /// Running-turn indicator ("Deep diving for 3s ···").
    Live {
        key: String,
        /// A clipped page from an older Host may not know the start.
        started_at: Option<i64>,
        /// Something other than a user message stands above it.
        divider: bool,
    },
    Assistant {
        key: String,
        top: f32,
        text: SharedString,
        live: bool,
        stopped: bool,
        /// Produced paths whose inline-code mentions render as file chips.
        files: Vec<SharedString>,
    },
    Actions {
        key: String,
        /// Follows the turn's changed or presented files card, whose group
        /// adds 4px above the row.
        after_card: bool,
        /// Reply rows whose text Copy joins when clicked.
        copy_text: SharedString,
        /// The `message.id` of the closing reply, which read aloud reads.
        message_id: Option<String>,
        total_tokens: u64,
        time: Option<i64>,
        seq: Option<i64>,
        feedback: Option<bool>,
        usage: Option<TurnUsage>,
        usage_open: bool,
        /// Only a trailing assistant reply keeps the footer visible at rest.
        hover_only: bool,
    },
    Error {
        key: String,
        text: SharedString,
    },
    /// The pictures a finished turn generated. They stay in view while the
    /// steps that made them are folded (image-conversation-node.js:27–43).
    Pictures {
        key: String,
        pictures: Rc<[Attached]>,
    },
    /// The card the model offered in its answer, by the card's id.
    ActionCard {
        key: String,
        card: String,
        after_card: bool,
    },
    /// The turn's `workspace/changes` card ("Edited math.py +3 -0").
    Changes {
        key: String,
        files: Vec<ChangedFile>,
        /// Whether the fold past four rows is open.
        unfolded: bool,
        /// `workspace/changes` event sequence, for the diff route.
        seq: i64,
        /// The summarized turn, for the review tab's title.
        turn: u64,
    },
}

#[derive(Clone, PartialEq)]
pub(super) struct CommandNode {
    name: Option<String>,
    args: Option<String>,
    outcome: Option<CommandOutcome>,
}

#[derive(Clone, PartialEq)]
struct CommandOutcome {
    text: Option<String>,
    error: bool,
}

impl ChatLine {
    /// The name its row keeps while its content changes.
    pub(super) fn key(&self) -> Option<&str> {
        match self {
            Self::Command { key, .. }
            | Self::Compact { key, .. }
            | Self::User { key, .. }
            | Self::Disclosure { key, .. }
            | Self::Retry { key, .. }
            | Self::TurnError { key, .. }
            | Self::MaxTokens { key }
            | Self::Answers { key, .. }
            | Self::Trigger { key, .. }
            | Self::Inherited { key }
            | Self::Presented { key, .. }
            | Self::Summary { key, .. }
            | Self::Live { key, .. }
            | Self::Assistant { key, .. }
            | Self::Actions { key, .. }
            | Self::Error { key, .. }
            | Self::Pictures { key, .. }
            | Self::ActionCard { key, .. }
            | Self::Changes { key, .. } => Some(key),
            Self::Step { member, .. } => Some(&member.key),
            Self::GoalCommandInput(_) | Self::Plans { .. } => None,
        }
    }

    /// Whether this is the sent message that is on its way to its place.
    pub(super) fn flying(&self) -> bool {
        matches!(self, Self::User { key, text, time, .. }
            if flight::part(key, text, *time) == flight::Part::Flying)
    }

    /// A closed turn ending in this row shows no actions, but its empty tail
    /// still takes the 4px flow gap.
    fn ends_without_tail(&self) -> bool {
        matches!(
            self,
            Self::Disclosure { .. }
                | Self::Step { .. }
                | Self::Summary { .. }
                | Self::Retry { .. }
                | Self::TurnError { .. }
                | Self::MaxTokens { .. }
        )
    }

    pub(super) fn assistant_bytes(&self) -> usize {
        match self {
            Self::Assistant { text, .. } => text.len(),
            _ => 0,
        }
    }
}

#[derive(Default)]
struct Group<'a> {
    user: Option<&'a TranscriptRow>,
    steering: Vec<(&'a TranscriptRow, activity::Steering)>,
    turn: Option<u64>,
    replies: Vec<&'a TranscriptRow>,
    /// Streaming reasoning and call rows, in block order.
    live_steps: Vec<&'a TranscriptRow>,
    errors: Vec<(&'a str, SharedString)>,
    end: Option<&'a TranscriptRow>,
    finished: Option<&'a TranscriptRow>,
    /// The error that ended the turn; such a turn has no `finished` row.
    failed: Option<&'a TranscriptRow>,
    commands: Vec<(&'a TranscriptRow, CommandNode)>,
    compactions: Vec<(&'a CommandCompaction, Option<&'a str>)>,
}

impl Group<'_> {
    /// So far the turn has only read messages steered before it began.
    fn only_opening_steering(&self) -> bool {
        self.user.is_none()
            && !self.steering.is_empty()
            && self.steering.iter().all(|(_, row)| !row.after_process)
            && self.replies.is_empty()
            && self.live_steps.is_empty()
            && self.finished.is_none()
    }
}

/// A sent message shown from the Host's acceptance until the Session log holds it.
pub(super) struct Echo {
    pub(super) request: String,
    pub(super) text: SharedString,
    pub(super) attached: Rc<[Attached]>,
    pub(super) time: i64,
    /// Shown in the queue strip instead of the transcript.
    pub(super) queued: bool,
    pub(super) accepted: bool,
}

impl Echo {
    fn line(&self) -> ChatLine {
        ChatLine::User {
            key: format!("echo:{}", self.request),
            text: self.text.clone(),
            attached: self.attached.clone(),
            time: Some(self.time),
            earlier: false,
            steering: None,
            waiting: true,
            gap: None,
        }
    }
}

/// The last ordinary prompt starts a new group after a finished turn. Indices
/// refer to the projected and displayed rows before retirement seats are added.
#[derive(Clone, Copy, Debug)]
pub(super) struct DeriveTail {
    pub(super) turn: u64,
    pub(super) source: usize,
    pub(super) start_seq: i64,
    pub(super) line: usize,
    after_process: bool,
}

/// The incomplete turn before the first projected row, if any.
#[derive(Clone, Copy, Default)]
pub(super) struct ProjectionHead {
    pub(super) turn: Option<u64>,
    work_from: Option<i64>,
}

impl ProjectionHead {
    pub(super) fn read(projection: &TranscriptProjection, activity: &Activity) -> Self {
        let turn = match projection.dropped_turn_boundary() {
            Some(DroppedTurnBoundary::Start(seq)) => activity.turn_of_start(seq),
            Some(DroppedTurnBoundary::End) => None,
            None => activity.leading_turn(),
        };
        let work_from = projection.dropped().then(|| projection.rows.iter().find_map(|row| row.seq)).flatten();
        Self { turn, work_from }
    }
}

/// Fold projection rows into oracle turn order: the user bubble, then (once
/// the turn ends) the "Completed in" disclosure with its collapsed steps, the
/// reply text, and the action row.
pub(super) fn derive_lines(
    rows: &[TranscriptRow],
    expanded: &HashSet<String>,
    feedback: &HashMap<String, bool>,
    activity: &Activity,
    running: bool,
    previous: &[ChatLine],
    prefs: ChatPrefs,
    session: Option<&str>,
    presented: &super::presented::PresentedUi,
    cards: Option<&super::action_cards::View>,
    echoes: &[&Echo],
    head: ProjectionHead,
    tail: Option<DeriveTail>,
) -> (Vec<ChatLine>, Vec<super::turn_rail::LoadedTurn>, Option<DeriveTail>) {
    // Borrow the text already held by the previous drawing. The index does not
    // keep an extra owned copy of every row key between derivations.
    let texts: HashMap<&str, &SharedString> = previous.iter().filter_map(|line| match line {
        ChatLine::User { key, text, .. } | ChatLine::Assistant { key, text, .. } => Some((key.as_str(), text)),
        ChatLine::Actions { key, copy_text, .. } => Some((key.strip_suffix(":actions")?, copy_text)),
        _ => None,
    }).collect();
    let mut shared = |key: &str, text: &str| -> SharedString {
        match texts.get(key).copied() {
            Some(existing) if existing.as_ref() == text => existing.clone(),
            _ => SharedString::from(text.to_owned()),
        }
    };
    let mut groups = vec![Group { turn: head.turn, ..Group::default() }];
    // `turn/start` precedes the user message it answers, so a started turn
    // belongs to the next user group, or to the current one if none follows.
    let mut pending_turn = tail.map(|cut| cut.turn);
    let mut pending_commands: HashMap<&str, (usize, usize)> = HashMap::new();
    let mut markers = Vec::new();
    let mut compacted = HashSet::new();
    for node in activity.manual_compactions().iter().filter(|_| tail.is_none()) {
        if let ConversationNode::Command {
            command_id,
            name,
            outcome,
            compaction: Some(marker),
            ..
        } = node
            && name.as_deref() == Some("compact")
        {
            markers.push((
                marker.as_ref(),
                outcome.as_ref().and_then(|value| value.text.as_deref()),
            ));
            compacted.insert(command_id.as_str());
        }
    }
    markers.sort_by_key(|(marker, _)| marker.seq);
    let mut markers = markers.into_iter().peekable();
    let mut tail_candidate = None;
    for (source, row) in rows.iter().enumerate() {
        while markers.peek().is_some_and(|(marker, _)| {
            row.seq
                .is_some_and(|seq| seq >= 0 && marker.seq <= seq as u64)
        }) {
            groups
                .last_mut()
                .expect("one group exists")
                .compactions
                .extend(markers.next());
        }
        match (&row.kind, &row.content) {
            (_, TranscriptRowContent::CommandRunning { id, name, args }) => {
                if id.as_deref().is_some_and(|id| compacted.contains(id)) {
                    continue;
                }
                let group_ix = groups.len() - 1;
                let commands = &mut groups[group_ix].commands;
                if let Some(id) = id {
                    pending_commands.insert(id, (group_ix, commands.len()));
                }
                commands.push((
                    row,
                    CommandNode {
                        name: Some(name.clone()),
                        args: args.clone(),
                        outcome: None,
                    },
                ));
            }
            (_, TranscriptRowContent::CommandFinished { id, text, error }) => {
                if id.as_deref().is_some_and(|id| compacted.contains(id)) {
                    continue;
                }
                let outcome = Some(CommandOutcome {
                    error: *error,
                    text: text.clone(),
                });
                if let Some((group, command)) =
                    id.as_deref().and_then(|id| pending_commands.remove(id))
                {
                    groups[group].commands[command].1.outcome = outcome;
                } else {
                    groups.last_mut().expect("one group exists").commands.push((
                        row,
                        CommandNode {
                            name: None,
                            args: None,
                            outcome,
                        },
                    ));
                }
            }
            (TranscriptRowKind::User, TranscriptRowContent::UserMessage { .. }) => {
                if let Some(steering) = row.seq.and_then(|seq| activity.steering(seq)) {
                    if pending_turn == Some(steering.turn) {
                        groups.push(Group {
                            turn: pending_turn.take(),
                            ..Group::default()
                        });
                    }
                    groups
                        .last_mut()
                        .expect("one group exists")
                        .steering
                        .push((row, steering));
                } else if groups.len() == 1 && (activity.is_leading_prompt(row.seq)
                    || head.work_from.is_some() && head.turn.is_some() && pending_turn.is_none()
                        && groups[0].user.is_none() && groups[0].finished.is_none() && groups[0].replies.is_empty())
                {
                    groups[0].user = Some(row);
                } else if let Some(group) = groups
                    .last_mut()
                    .filter(|group| group.only_opening_steering())
                {
                    group.user = Some(row);
                } else {
                    if let Some(turn) = pending_turn
                        && source != 0
                        && matches!(rows[source - 1].content, TranscriptRowContent::TurnStarted)
                        && let Some(seq) = rows[source - 1].seq
                        && groups.last().is_some_and(|previous| previous.finished.is_some())
                    {
                        tail_candidate = Some((groups.len(), turn, source - 1, seq));
                    }
                    groups.push(Group {
                        user: Some(row),
                        turn: pending_turn.take(),
                        ..Group::default()
                    });
                }
            }
            (TranscriptRowKind::Assistant, TranscriptRowContent::Raw(_)) => {
                let group = groups.last_mut().expect("one group exists");
                group.replies.push(row);
                if row.stats.is_some() {
                    group.end = Some(row);
                }
            }
            (TranscriptRowKind::Reasoning, TranscriptRowContent::Raw(_))
            | (TranscriptRowKind::Process, TranscriptRowContent::ToolCalling { .. })
                if row.streaming =>
            {
                groups
                    .last_mut()
                    .expect("one group exists")
                    .live_steps
                    .push(row);
            }
            (TranscriptRowKind::Error, TranscriptRowContent::AgentError { message, ends_turn }) => {
                if *ends_turn {
                    groups.last_mut().expect("one group exists").failed = Some(row);
                }
                if let Some(message) = message {
                    let group = groups.last_mut().expect("one group exists");
                    group.errors.push((&row.key, message.clone().into()));
                }
            }
            (TranscriptRowKind::Notice, TranscriptRowContent::TurnStarted) => {
                if let Some(previous) = pending_turn.take() {
                    let group = groups.last_mut().expect("one group exists");
                    group.turn.get_or_insert(previous);
                }
                let started = row.seq.and_then(|seq| activity.turn_of_start(seq));
                // No user message claims a turn that a trigger started, or
                // that ended before it read its message.
                match started {
                    Some(turn)
                        if activity.trigger(turn).is_some()
                            || !activity.unread(turn).is_empty() =>
                    {
                        groups.push(Group {
                            turn: Some(turn),
                            ..Group::default()
                        });
                    }
                    _ => {
                        if let Some(clipped) = head.turn
                            && groups.last().is_some_and(|group| group.turn == Some(clipped))
                        {
                            // A new promptless turn cannot take over the clipped group.
                            groups.push(Group::default());
                        }
                        pending_turn = started;
                    }
                }
            }
            (TranscriptRowKind::Notice, TranscriptRowContent::TurnFinished) => {
                let group = groups.last_mut().expect("one group exists");
                if let Some(turn) = pending_turn.take() {
                    group.turn = Some(turn);
                }
                group.finished = Some(row);
            }
            _ => {}
        }
    }
    groups
        .last_mut()
        .expect("one group exists")
        .compactions
        .extend(markers);

    if let Some(turn) = pending_turn {
        let group = groups.last_mut().expect("one group exists");
        if group.finished.is_some() || group.failed.is_some()
            || group.turn.is_some_and(|previous| previous != turn)
        {
            groups.push(Group {
                turn: Some(turn),
                ..Group::default()
            });
        } else {
            group.turn.get_or_insert(turn);
        }
    }
    let mut echoes = echoes.iter();
    let mut lines = Vec::new();
    let mut turns: Vec<super::turn_rail::LoadedTurn> = Vec::new();
    let mut divider_done = false;
    let last = groups.len() - 1;
    let mut plugin_calls = Vec::new();
    let mut boundary = None;
    for (ix, group) in groups.into_iter().enumerate().skip(usize::from(tail.is_some())) {
        if tail_candidate.is_some_and(|(index, _, _, _)| index == ix && ix == last)
            && activity.inherited_seq().is_none()
            && activity.manual_compactions().is_empty()
            && group.finished.is_none()
            && echoes.as_slice().is_empty()
            && !lines.is_empty()
        {
            let (_, turn, source, start_seq) = tail_candidate.unwrap();
            boundary = Some(DeriveTail {
                turn, source, start_seq, line: lines.len(),
                after_process: lines.last().is_some_and(ChatLine::ends_without_tail),
            });
        }
        let steps = group.turn.map_or(&[][..], |turn| activity.steps(turn));
        let unread = group.turn.map_or(&[][..], |turn| activity.unread(turn));
        let work_from = if ix == 0 { head.work_from } else { None };
        let visible_step = |step: &Step| {
            work_from.is_none_or(|from| step.seq >= from) && !group
                .turn
                .is_some_and(|turn| activity.is_trigger_step(turn, step))
        };
        let turn_key = match (group.user, group.turn) {
            (Some(user), _) => user.key.clone(),
            (None, Some(turn)) => format!("turn:{turn}"),
            (None, None) => "turn:head".to_owned(),
        };
        for (ordinal, step) in steps.iter().enumerate()
            .filter(|(_, step)| tail.is_none() && work_from.is_none_or(|from| step.seq >= from))
        {
            if let Some(call) = &step.call
                && super::plugin_bridge::may_draw_tool(call.name())
            {
                plugin_calls.push(call.for_plugin(&format!("{turn_key}:step:{ordinal}")));
            }
        }
        if !divider_done && let Some(marker) = activity.inherited_seq() {
            let first_seq = group
                .user
                .and_then(|user| user.seq)
                .or_else(|| group.turn.and_then(|turn| activity.start_seq(turn)));
            if first_seq.is_some_and(|seq| seq > marker) {
                divider_done = true;
                lines.push(ChatLine::Inherited {
                    key: "inherited-history".to_owned(),
                });
            }
        }
        if let Some(turn) = group.turn.and_then(|turn| u32::try_from(turn).ok())
            && turns.last().is_none_or(|last| last.turn != turn)
        {
            let prompt = group.user.and_then(|user| match &user.content {
                TranscriptRowContent::UserMessage { text, .. } => Some(text.as_str()),
                _ => None,
            });
            let prompt = prompt.or_else(|| unread.first().map(|row| row.text.as_ref()));
            let response = group
                .replies
                .iter()
                .rev()
                .find_map(|reply| match &reply.content {
                    TranscriptRowContent::Raw(text) if !text.trim().is_empty() => {
                        Some(text.as_str())
                    }
                    _ => None,
                });
            turns.push(super::turn_rail::LoadedTurn::new(
                turn,
                lines.len(),
                prompt,
                response,
                activity.trigger(u64::from(turn)).map(|trigger| trigger.title),
            ));
        }
        let steering_line =
            |row: &TranscriptRow, steering, shared: &mut dyn FnMut(&str, &str) -> SharedString| {
                let TranscriptRowContent::UserMessage { text, attachments } = &row.content else {
                    unreachable!()
                };
                ChatLine::User {
                    key: row.key.clone(),
                    text: shared(&row.key, text),
                    attached: from_blocks(attachments),
                    time: row.time,
                    earlier: false,
                    steering: Some(steering),
                    waiting: false,
                    gap: None,
                }
            };
        let opening = |before: bool| {
            group.steering.iter().filter(move |(row, steering)| {
                !steering.after_process
                    && before == group.user.is_some_and(|user| row.seq < user.seq)
            })
        };
        for (row, steering) in opening(true) {
            lines.push(steering_line(row, *steering, &mut shared));
        }
        if let Some(user) = group.user
            && let TranscriptRowContent::UserMessage { text, attachments } = &user.content
        {
            lines.push(ChatLine::User {
                key: user.key.clone(),
                text: shared(&user.key, text),
                attached: from_blocks(attachments),
                time: user.time,
                earlier: false,
                steering: None,
                waiting: false,
                gap: None,
            });
        }
        for (row, steering) in opening(false) {
            lines.push(steering_line(row, *steering, &mut shared));
        }
        lines.extend(unread.iter().map(|row| ChatLine::User {
            key: format!("unread:{}", row.id),
            text: row.text.clone(),
            attached: row.attached(),
            time: group.turn.and_then(|turn| activity.began(turn)),
            earlier: false,
            steering: None,
            waiting: false,
            gap: None,
        }));
        let answers = group
            .turn
            .map(|turn| activity.answers(turn))
            .unwrap_or_default();
        let answers_line = |answers: &activity::Answers| ChatLine::Answers {
            key: format!("{turn_key}:answers:{}", answers.call_id),
            top: if answers.place == activity::AnswerPlace::Opening && ix == 0 {
                16.0
            } else {
                4.0
            },
            answers: answers.clone(),
        };
        lines.extend(
            answers
                .iter()
                .filter(|answers| answers.place == activity::AnswerPlace::Opening)
                .map(answers_line),
        );
        let later_answers = || {
            answers
                .iter()
                .filter(|answers| answers.place != activity::AnswerPlace::Opening)
        };
        // The started turn has not logged the message that opened it.
        if ix == last
            && group.turn.is_some_and(|turn| activity.outcome(turn).is_none())
            && group.user.is_none()
            && group.finished.is_none()
        {
            lines.extend(echoes.by_ref().map(|echo| echo.line()));
        }
        if let Some(turn) = group.turn
            && let Some(trigger) = activity.trigger(turn)
        {
            let key = format!("{turn_key}:trigger");
            lines.push(ChatLine::Trigger {
                expanded: expanded.contains(&key),
                key,
                trigger: trigger.clone(),
                gap: if lines.is_empty() { 16.0 } else { 4.0 },
            });
        }
        let stats = group.end.and_then(|row| row.stats.as_ref());
        let stopped = group.turn.is_some_and(|turn| {
            matches!(activity.outcome(turn), Some(activity::TurnOutcome::Stopped))
        });
        let failed_turn = group.turn.is_some_and(|turn| {
            matches!(
                activity.outcome(turn),
                Some(activity::TurnOutcome::Error { .. })
            )
        });
        let latest = ix == last;
        let running_turn = running
            && group.finished.is_none()
            && latest
            && (group.user.is_some() || group.turn.is_some())
            && (!activity.is_running() || group.turn.is_some_and(|turn| activity.is_current(turn)));
        let duration_ms = group
            .turn
            .and_then(|turn| activity.duration(turn))
            .or_else(|| stats.and_then(|stats| stats.duration_ms))
            .or((failed_turn || stopped).then_some(0))
            .filter(|_| !running_turn);
        let files = group
            .turn
            .map(|turn| activity.produced(turn))
            .unwrap_or_default();
        let final_reply = group.replies.last().map(|reply| reply.key.as_str());
        let mut reply_line =
            |reply: &TranscriptRow, shared: &mut dyn FnMut(&str, &str) -> SharedString| {
                let TranscriptRowContent::Raw(text) = &reply.content else {
                    unreachable!()
                };
                ChatLine::Assistant {
                    key: reply.key.clone(),
                    top: 0.0,
                    text: shared(&reply.key, text),
                    live: reply.streaming,
                    stopped: stopped && final_reply == Some(reply.key.as_str()),
                    files: files.clone(),
                }
            };
        // Input the model took mid-turn keeps the whole turn open.
        let interleaved_input = group
            .steering
            .iter()
            .any(|(_, steering)| steering.after_process)
            || later_answers().any(|answers| answers.place == activity::AnswerPlace::Interleaved);
        let always_open = running_turn
            || interleaved_input
            || stopped
            || failed_turn
            || !prefs.folds_turns()
            || duration_ms.is_none();
        // Count replies, not their text blocks. A clipped head can hide replies
        // but must not collapse the visible work before its first page arrives.
        let compact = prefs.detail == TranscriptViewMode::Compact;
        let long_open = !always_open && !prefs.final_reply_only && (
            head.turn.is_some() && head.turn == group.turn
                || (compact || steps.iter().any(visible_step)) && (!compact && later_answers().next().is_some() || {
                    let mut prior = None;
                    group.replies.iter().filter(|reply| {
                        if let Some(seq) = reply.seq && prior != Some(seq)
                            && matches!(&reply.content, TranscriptRowContent::Raw(text) if !text.trim().is_empty())
                        {
                            prior = Some(seq);
                            true
                        } else { false }
                    }).nth(if compact { 6 } else { 1 }).is_some()
                })
        );
        // The collapse choice survives both a new turn and paging in the user
        // row that ordinarily supplies the turn's display key.
        let closed_key = group.turn.map_or_else(|| format!("{turn_key}:closed"), |turn| format!("turn:{turn}:closed"));
        let auto_open = long_open || prefs.collapse_on_next_input && latest;
        let stored_closed = expanded.contains(&closed_key);
        let stored_open = expanded.contains(&turn_key);
        let open = always_open || !stored_closed && (auto_open || stored_open);
        let foldable = !always_open
            && (steps.iter().any(visible_step)
                || (prefs.final_reply_only && group.replies.len() > 1));
        let disclosure = duration_ms.map(|duration_ms| ChatLine::Disclosure {
            key: group.turn.map_or_else(|| format!("{turn_key}:process"), |turn| format!("turn:{turn}:process")),
            toggle: if open && auto_open || stored_closed {
                closed_key
            } else {
                turn_key.clone()
            },
            duration_ms,
            expanded: open,
            foldable,
            failed: failed_turn,
            stopped,
        });
        let flow_start = lines.len();
        lines.extend(disclosure);
        if open {
            enum StepSource<'a> {
                Saved(&'a Step),
                Streaming(Step),
            }
            impl StepSource<'_> {
                fn step(&self) -> &Step {
                    match self {
                        Self::Saved(step) => step,
                        Self::Streaming(step) => step,
                    }
                }
            }
            enum Row<'a> {
                Step(usize, StepSource<'a>),
                Reply(&'a TranscriptRow),
                Steering(&'a TranscriptRow, activity::Steering),
                Answers(&'a activity::Answers),
            }
            let live_index = |row: &TranscriptRow| {
                row.key
                    .rsplit(':')
                    .next()
                    .and_then(|index| index.parse::<u32>().ok())
                    .unwrap_or_default()
            };
            let mut rows: Vec<((i64, u32), Row<'_>)> = Vec::new();
            for (ordinal, step) in steps
                .iter()
                .enumerate()
                .filter(|(_, step)| visible_step(step))
            {
                rows.push((
                    (step.seq, u32::from(step.rank)),
                    Row::Step(ordinal, StepSource::Saved(step)),
                ));
            }
            if running_turn {
                // A settled message pushes its steps in block order, so a live
                // row keeps its key, and its open state, when it settles.
                let mut ordinal = steps.len();
                // Only the message's last block is still being written.
                let tail = group
                    .live_steps
                    .iter()
                    .chain(group.replies.iter().filter(|reply| reply.seq.is_none()))
                    .map(|row| live_index(row))
                    .max();
                for row in &group.live_steps {
                    let step = match &row.content {
                        TranscriptRowContent::Raw(text) if Some(live_index(row)) == tail => {
                            Step::live_reasoning(text)
                        }
                        TranscriptRowContent::Raw(text) => {
                            Step::live_reasoning(text).map(|step| {
                                step.written(prefs.detail != TranscriptViewMode::Compact)
                            })
                        }
                        TranscriptRowContent::ToolCalling { name, arguments } => {
                            Some(activity.preparing(name, arguments))
                        }
                        _ => None,
                    };
                    if let Some(step) = step {
                        rows.push((
                            (i64::MAX, live_index(row)),
                            Row::Step(ordinal, StepSource::Streaming(step)),
                        ));
                        ordinal += 1;
                    }
                }
            }
            rows.extend(group.replies.iter().map(|reply| {
                let at = match reply.seq {
                    Some(seq) => (seq, 1),
                    None => (i64::MAX, live_index(reply)),
                };
                (at, Row::Reply(reply))
            }));
            rows.extend(
                group
                    .steering
                    .iter()
                    .filter(|(_, steering)| steering.after_process)
                    .map(|(row, steering)| {
                        (
                            (row.seq.unwrap_or(i64::MAX), 1),
                            Row::Steering(row, *steering),
                        )
                    }),
            );
            rows.extend(later_answers().map(|answers| ((answers.seq, 1), Row::Answers(answers))));
            rows.sort_by_key(|(at, _)| *at);
            // Only sub-calls change the chronological order.
            let nested = rows.iter().any(|(_, row)| matches!(row, Row::Step(_, source) if source.step().parent.is_some()));
            if nested {
                let calls: Vec<_> = rows
                    .iter()
                    .map(|(_, row)| match row {
                        Row::Step(_, source) => (source.step().call_id(), source.step().parent.as_deref()),
                        _ => (None, None),
                    })
                    .collect();
                let order = program_call::nest_order(&calls);
                let mut slots: Vec<_> = rows.into_iter().map(Some).collect();
                rows = order.into_iter().filter_map(|ix| slots[ix].take()).collect();
            }
            let mut sub_calls: HashMap<String, Vec<String>> = HashMap::new();
            for (_, row) in &rows {
                if let Row::Step(_, source) = row
                    && let (Some(parent), Some(call)) = (&source.step().parent, &source.step().call)
                {
                    sub_calls
                        .entry(parent.clone())
                        .or_default()
                        .push(call.name().to_owned());
                }
            }
            let mut tree: HashMap<String, Branch> = HashMap::new();
            // Verbose work details shows program rows open without a toggle.
            let programs_open = prefs.detail == TranscriptViewMode::Verbose;
            // Detailed shows single rows while a turn runs, so one that stays open keeps them.
            let grouped = prefs.group_steps(!running_turn, latest)
                && !(long_open && prefs.detail == TranscriptViewMode::Detailed);
            let mut members: Vec<Member> = Vec::new();
            let flush = |members: &mut Vec<Member>, closed: bool, lines: &mut Vec<ChatLine>| {
                if members.is_empty() {
                    return;
                }
                // A reminder alongside work is an ordinary context member.
                // On its own it must not create a new, named work group.
                if !grouped || members.iter().all(|member| {
                    member.step.context.as_ref().is_some_and(|message| message.is_progress_note())
                }) {
                    super::steps::assign_guides(members);
                    lines.extend(
                        members
                            .drain(..)
                            .map(|member| ChatLine::Step { top: 0.0, member }),
                    );
                    return;
                }
                // Only root calls name the group; sub-calls live inside their program.
                let group_steps: Vec<&Step> = members
                    .iter()
                    .filter(|member| {
                        matches!(member.seat, Seat::Row | Seat::Program { .. })
                            && member.step.parent.is_none()
                    })
                    .map(|member| &member.step)
                    .collect();
                let kinds = activity::group_kinds(&group_steps);
                let live = (!closed).then(|| {
                    let mut title = activity::live_title(&group_steps);
                    if !prefs.live_detail() {
                        title.detail = SharedString::default();
                    }
                    title
                });
                let key = format!("{}:group", members[0].key);
                let is_open = expanded.contains(&key);
                let history_span = members.iter().map(|member| member.step.seq).filter(|seq| *seq > 0)
                    .fold(None, |span: Option<(i64, i64)>, seq| {
                        Some(span.map_or((seq, seq), |(first, last)| (first.min(seq), last.max(seq))))
                    });
                let members = if is_open {
                    super::steps::assign_guides(members);
                    std::mem::take(members)
                } else {
                    members.clear();
                    Vec::new()
                };
                lines.push(ChatLine::Summary {
                    key,
                    history_span,
                    top: 0.0,
                    kinds,
                    live,
                    expanded: is_open,
                    members,
                });
            };
            for (_, row) in rows {
                match row {
                    Row::Step(ordinal, source) => {
                        let key = format!("{turn_key}:step:{ordinal}");
                        let step = match source {
                            StepSource::Saved(step) => {
                                let mut step = step.clone();
                                if step.kind == StepKind::Thinking && prefs.detail == TranscriptViewMode::Compact {
                                    step.summary = SharedString::default();
                                }
                                step
                            }
                            StepSource::Streaming(step) => step,
                        };
                        if let Some(notice @ activity::Notice::Retry { .. }) = &step.notice {
                            flush(&mut members, true, &mut lines);
                            let key = format!("{key}:retry");
                            lines.push(ChatLine::Retry {
                                expanded: expanded.contains(&key),
                                key,
                                top: 0.0,
                                notice: notice.clone(),
                                grouped,
                            });
                        } else {
                            let depth = step_depth(&step, steps);
                            let place = if nested {
                                place(&mut tree, &sub_calls, expanded, programs_open, &key, &step)
                            } else {
                                Place::Shown
                            };
                            match place {
                                Place::Hidden => {}
                                Place::Omitted {
                                    program,
                                    hidden,
                                    total,
                                } => members.push(Member {
                                    key: format!("{program}:omitted"),
                                    step: Step::new(StepKind::Tools),
                                    expanded: false,
                                    depth,
                                    guides: Vec::new(),
                                    seat: Seat::Omitted {
                                        program,
                                        hidden,
                                        total,
                                    },
                                }),
                                Place::Shown => {
                                    let open = expanded.contains(&key);
                                    let program = step
                                        .call
                                        .as_ref()
                                        .filter(|call| program_call::is_program(call.name()))
                                        .map(|call| {
                                            sub_calls.get(call.call_id()).cloned().unwrap_or_default()
                                        });
                                    let open = open || programs_open && program.is_some();
                                    let own = program.is_some() && open;
                                    let own_member = own.then(|| {
                                        let own_key = format!("{key}:own");
                                        Member {
                                            expanded: expanded.contains(&own_key),
                                            key: own_key,
                                            depth: depth + 1,
                                            guides: Vec::new(),
                                            step: step.clone(),
                                            seat: Seat::Own,
                                        }
                                    });
                                    members.push(Member {
                                        expanded: open,
                                        key,
                                        depth,
                                        guides: Vec::new(),
                                        step,
                                        seat: match program {
                                            Some(sub_calls) => Seat::Program {
                                                sub_calls,
                                                collapsible: !programs_open,
                                            },
                                            None => Seat::Row,
                                        },
                                    });
                                    members.extend(own_member);
                                }
                            }
                        }
                    }
                    Row::Reply(reply) => {
                        flush(&mut members, true, &mut lines);
                        lines.push(reply_line(reply, &mut shared));
                    }
                    Row::Steering(row, steering) => {
                        flush(&mut members, true, &mut lines);
                        lines.push(steering_line(row, steering, &mut shared));
                    }
                    Row::Answers(answers) => {
                        flush(&mut members, true, &mut lines);
                        lines.push(answers_line(answers));
                    }
                }
            }
            flush(&mut members, !running_turn, &mut lines);
            // Oracle marks only the response part: text a later step follows
            // belongs to the process and keeps no Stopped badge.
            let mut followed = false;
            for line in lines[flow_start..].iter_mut().rev() {
                match line {
                    ChatLine::Step { .. } | ChatLine::Summary { .. } => followed = true,
                    ChatLine::Assistant { stopped, .. } if followed => *stopped = false,
                    _ => {}
                }
            }
        } else {
            let first = if prefs.final_reply_only {
                group.replies.len().saturating_sub(1)
            } else {
                0
            };
            let mut answers = later_answers().peekable();
            for reply in &group.replies[first..] {
                while let Some(answers) =
                    answers.next_if(|answers| reply.seq.is_none_or(|seq| answers.seq < seq))
                {
                    lines.push(answers_line(answers));
                }
                lines.push(reply_line(reply, &mut shared));
            }
            lines.extend(answers.map(answers_line));
        }
        set_flow_gaps(&mut lines, flow_start);
        if running_turn && let Some(turn) = group.turn {
            lines.push(ChatLine::Live {
                key: format!("{turn_key}:live"),
                started_at: activity.asked_at(turn),
                divider: !matches!(
                    lines.last(),
                    None | Some(ChatLine::User { .. } | ChatLine::Trigger { .. })
                ),
            });
        }
        let outcome = group.turn.and_then(|turn| activity.outcome(turn));
        match outcome {
            Some(activity::TurnOutcome::Error { code, message }) => {
                lines.push(ChatLine::TurnError {
                    key: format!("{turn_key}:error"),
                    code: code.clone(),
                    message: message.clone().into(),
                });
            }
            Some(activity::TurnOutcome::MaxTokens) => lines.push(ChatLine::MaxTokens {
                key: format!("{turn_key}:max-tokens"),
            }),
            Some(activity::TurnOutcome::Stopped) => {}
            None => lines.extend(group.errors.into_iter().map(|(key, text)| ChatLine::Error {
                key: key.to_owned(),
                text,
            })),
        }
        let footer_hover_only =
            ix != last || !matches!(lines.last(), Some(ChatLine::Assistant { .. }));
        // An answer without usage numbers is no `end`; its turn still finishes.
        let ended = group.end.is_some() || group.finished.is_some();
        if ended {
            let pictures = take_pictures(&mut lines[flow_start..], steps);
            if !pictures.is_empty() {
                lines.push(ChatLine::Pictures {
                    key: format!("{turn_key}:pictures"),
                    pictures,
                });
            }
        }
        if let Some(turn) = group.turn
            && ended
            && !activity.changes(turn).is_empty()
        {
            lines.push(ChatLine::Changes {
                key: format!("{turn_key}:changes"),
                files: activity.changes(turn).to_vec(),
                unfolded: expanded.contains(&format!("{turn_key}:changes")),
                seq: activity.changes_seq(turn).unwrap_or_default(),
                turn,
            });
        }
        if let Some(turn) = group.turn
            && ended
            && !activity.presented(turn).is_empty()
        {
            let key = format!("{turn_key}:presented");
            let files = activity.presented(turn).to_vec();
            let views = files
                .iter()
                .map(|file| {
                    presented.view(super::presented::file_url(
                        session.unwrap_or_default(),
                        file.seq,
                        file.index,
                    ))
                })
                .collect();
            lines.push(ChatLine::Presented {
                after_card: super::action_cards::follows_card(&lines),
                all: expanded.contains(&key),
                key,
                files,
                host: presented.host.clone(),
                views,
            });
        }
        if let Some(turn) = group.turn
            && !activity.settled_plans(turn).is_empty()
        {
            lines.push(ChatLine::Plans {
                after_card: super::action_cards::follows_card(&lines),
                plans: activity.settled_plans(turn).to_vec(),
            });
        }
        if let Some(finished) = group.finished.or(group.failed).or(group
            .end
            .filter(|_| stats.is_some_and(|stats| stats.duration_ms.is_some())))
            && let Some((closing, text)) = group.replies.iter().rev().find_map(|reply| {
                let text = reply
                    .content
                    .raw_text()
                    .filter(|text| !text.trim().is_empty())?;
                (!reply.streaming && reply.seq.is_some()).then_some((*reply, text))
            })
        {
            let branch_unavailable = group.turn.is_some_and(|turn| activity.cut_off(turn));
            let usage = group
                .turn
                .and_then(|turn| activity.usage(turn))
                .filter(|_| !prefs.compact_usage);
            let total = usage.map_or(0, |usage| usage.total_tokens);
            crate::diagnostics::set_turn_usage_tokens(total);
            if let Some(turn) = group.turn
                && let Some(card) = super::action_cards::offered(cards, turn)
            {
                lines.push(ChatLine::ActionCard {
                    key: format!("{turn_key}:card"),
                    card: card.to_owned(),
                    after_card: super::action_cards::follows_card(&lines),
                });
            }
            let after_card = super::action_cards::follows_card(&lines);
            let copy_text = lines[flow_start..].iter().rev().find_map(|line| match line {
                ChatLine::Assistant { key, text, .. } if key == &closing.key => Some(text.clone()),
                _ => None,
            }).unwrap_or_else(|| shared(&closing.key, text));
            lines.push(ChatLine::Actions {
                after_card,
                key: format!("{}:actions", closing.key),
                copy_text,
                message_id: closing.message_id.clone(),
                total_tokens: total,
                time: finished.time,
                seq: group
                    .finished
                    .or(group.failed)
                    .and_then(|end| end.seq)
                    .filter(|_| !branch_unavailable),
                feedback: feedback.get(&closing.key).copied(),
                usage: usage.cloned(),
                usage_open: expanded.contains(&format!("{}:usage", closing.key)),
                hover_only: footer_hover_only,
            });
        }
        let mut markers = group.compactions.into_iter().peekable();
        let compaction = |marker: &CommandCompaction, fallback: Option<&str>| {
            let key = format!("compact-{}", marker.seq);
            ChatLine::Compact {
                expanded: expanded.contains(&key), key, marker: marker.clone(), fallback: fallback.map(str::to_owned),
            }
        };
        for (row, node) in group.commands {
            if node.name.as_deref() == Some("permission") {
                continue;
            }
            while markers.peek().is_some_and(|(marker, _)| {
                row.seq
                    .is_some_and(|seq| seq >= 0 && marker.seq < seq as u64)
            }) {
                if let Some((marker, fallback)) = markers.next() {
                    lines.push(compaction(marker, fallback));
                }
            }
            if node.name.as_deref() == Some("goal") {
                let text = format!(
                    "/goal{}",
                    node.args.as_deref().unwrap_or_default().trim_end()
                );
                lines.push(ChatLine::GoalCommandInput(shared(
                    &format!("{}:input", row.key),
                    &text,
                )));
            }
            lines.push(ChatLine::Command {
                key: row.key.clone(),
                expanded: expanded.contains(&row.key),
                node,
            });
        }
        lines.extend(markers.map(|(marker, fallback)| compaction(marker, fallback)));
    }
    if !divider_done && activity.inherited_seq().is_some() {
        lines.push(ChatLine::Inherited {
            key: "inherited-history".to_owned(),
        });
    }
    // The page can start after everything of the running turn that has a row.
    if running && let Some(turn) = activity.current_turn()
        && !lines.iter().rev().any(|line| matches!(line, ChatLine::Live { .. }))
    {
        lines.push(ChatLine::Live {
            key: format!("turn:{turn}:live"),
            started_at: activity.asked_at(turn),
            divider: !matches!(lines.last(), None | Some(ChatLine::User { .. } | ChatLine::Trigger { .. })),
        });
    }
    // A message the running turn has not read yet stands where it will be once
    // the turn did, above the running line, so nothing moves when that happens.
    let running_line = lines.iter().rposition(|line| matches!(line, ChatLine::Live { .. }));
    let below = lines.split_off(running_line.unwrap_or(lines.len()));
    let unread = activity.waiting_steering().map(|(id, message)| ChatLine::User {
        key: format!("waiting:{id}"),
        text: message.text.clone(),
        attached: message.attached.clone(),
        time: message.time,
        earlier: false,
        steering: None,
        waiting: true,
        gap: None,
    });
    for mut line in unread.chain(echoes.map(|echo| echo.line())) {
        if let ChatLine::User { gap, .. } = &mut line {
            *gap = match lines.last() {
                None => None,
                Some(ChatLine::User { .. } | ChatLine::Trigger { .. }) => Some(4.0),
                Some(_) if running_line.is_some() => Some(steering_gap(prefs.font_size)),
                Some(line) => Some(if line.ends_without_tail() { 8.0 } else { 4.0 }),
            };
        }
        lines.push(line);
    }
    let after_message = matches!(lines.last(), Some(ChatLine::User { .. }));
    lines.extend(below);
    if after_message
        && let Some(ChatLine::Live { divider, .. }) = running_line.and_then(|_| {
            lines.iter_mut().rev().find(|line| matches!(line, ChatLine::Live { .. }))
        })
    {
        *divider = false;
    }
    let last_user = lines
        .iter()
        .rposition(|line| matches!(line, ChatLine::User { waiting: false, .. }));
    let mut after_process = tail.is_some_and(|cut| cut.after_process);
    for (ix, line) in lines.iter_mut().enumerate() {
        let follows = std::mem::replace(&mut after_process, line.ends_without_tail());
        if let ChatLine::User {
            earlier,
            steering,
            waiting: false,
            gap,
            ..
        } = line
        {
            if follows && steering.is_none_or(|row| !row.after_process) {
                *gap = Some(8.0);
            }
            *earlier = Some(ix) != last_user;
        } else if let ChatLine::Trigger { gap, .. } = line
            && follows
        {
            *gap = 8.0;
        }
    }
    // A Turn whose group rendered no row has no anchor of its own.
    let ends: Vec<usize> = turns
        .iter()
        .skip(1)
        .map(|next| next.line)
        .chain(std::iter::once(lines.len()))
        .collect();
    let turns = turns
        .into_iter()
        .zip(ends)
        .filter(|(turn, end)| turn.line < *end)
        .map(|(turn, _)| turn)
        .collect();
    if tail.is_none() {
        super::plugin_bridge::tool_calls(session, plugin_calls);
    }
    (lines, turns, boundary.or(tail))
}

/// A count with the `en-US` digit grouping.
pub(super) fn grouped(count: u64) -> String {
    let digits = count.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// The pictures a finished turn made, taken out of the rows of `lines`: each
/// is drawn once, after the reply.
fn take_pictures(lines: &mut [ChatLine], steps: &[Step]) -> Rc<[Attached]> {
    for line in lines {
        let members = match line {
            ChatLine::Step { member, .. } => std::slice::from_mut(member),
            ChatLine::Summary { members, .. } => members.as_mut_slice(),
            _ => continue,
        };
        for member in members {
            if !member.step.generated.is_empty() {
                member.step.generated = Rc::default();
            }
        }
    }
    steps.iter().flat_map(|step| step.generated.iter().cloned()).collect()
}

/// Vertical gaps of one turn's process rows (`--dsh-chat-flow-gap`): 16px
/// around the process control, 12px around replies, 4px elsewhere.
fn set_flow_gaps(lines: &mut [ChatLine], start: usize) {
    for ix in start..lines.len() {
        // A folded control keeps its hidden rows between itself and the reply.
        let after_control = ix == start
            || ix > 0
                && matches!(
                    lines[ix - 1],
                    ChatLine::Disclosure {
                        expanded,
                        foldable,
                        ..
                    } if expanded || !foldable
                );
        let reply = |line: &ChatLine| matches!(line, ChatLine::Assistant { .. });
        let gap = if ix == 0 || after_control {
            16.0
        } else if reply(&lines[ix]) || reply(&lines[ix - 1]) {
            12.0
        } else {
            4.0
        };
        match &mut lines[ix] {
            ChatLine::Step { top, member } => *top = if member.depth > 0 { 0.0 } else { gap },
            ChatLine::Summary { top, .. }
            | ChatLine::Retry { top, .. }
            | ChatLine::Answers { top, .. }
            | ChatLine::Assistant { top, .. } => *top = gap,
            _ => {}
        }
    }
}

/// What the transcript knows of one shown or hidden tool call while laying
/// out its turn.
struct Branch {
    key: String,
    hidden: bool,
    /// Sub-calls show: always under a plain call, while open under a program.
    open: bool,
    /// Sub-calls met so far.
    seen: usize,
}

enum Place {
    Shown,
    Hidden,
    /// The first sub-call past the program's listed count.
    Omitted {
        program: String,
        hidden: usize,
        total: usize,
    },
}

/// Whether `step` shows under the calls that dispatched it (`ToolCallTree`):
/// only while every program above it is open, and only within its program's
/// listed sub-calls.
fn place(
    tree: &mut HashMap<String, Branch>,
    sub_calls: &HashMap<String, Vec<String>>,
    expanded: &HashSet<String>,
    programs_open: bool,
    key: &str,
    step: &Step,
) -> Place {
    let mut place = Place::Shown;
    if let Some(parent) = step.parent.as_deref()
        && let Some(branch) = tree.get_mut(parent)
    {
        let total = sub_calls.get(parent).map_or(0, Vec::len);
        let index = branch.seen;
        branch.seen += 1;
        let limit = program_call::limit(&branch.key, total);
        place = if branch.hidden || !branch.open {
            Place::Hidden
        } else if index == limit {
            Place::Omitted {
                program: branch.key.clone(),
                hidden: total - limit,
                total,
            }
        } else if index > limit {
            Place::Hidden
        } else {
            Place::Shown
        };
    }
    if let Some(call) = &step.call {
        let program = program_call::is_program(call.name());
        tree.insert(
            call.call_id().to_owned(),
            Branch {
                key: key.to_owned(),
                hidden: !matches!(place, Place::Shown),
                open: !program || programs_open || expanded.contains(key),
                seen: 0,
            },
        );
    }
    place
}

/// Nesting depth of `step` under the tool calls that dispatched it.
fn step_depth(step: &Step, steps: &[Step]) -> usize {
    let mut depth = 0;
    let mut parent = step.parent.as_deref();
    while let Some(id) = parent
        && depth < 8
    {
        depth += 1;
        parent = steps
            .iter()
            .find(|candidate| candidate.call_id() == Some(id))
            .and_then(|candidate| candidate.parent.as_deref());
    }
    depth
}

/// `color-mix(in srgb, l1 75%, l2)`, which weighs each colour by its alpha.
fn running_divider(l1: gpui::Rgba, l2: gpui::Rgba) -> gpui::Rgba {
    let a = l1.a * 0.75 + l2.a * 0.25;
    let mix = |x: f32, y: f32| (x * l1.a * 0.75 + y * l2.a * 0.25) / a.max(f32::EPSILON);
    gpui::Rgba {
        r: mix(l1.r, l2.r),
        g: mix(l1.g, l2.g),
        b: mix(l1.b, l2.b),
        a,
    }
}

fn now_ms() -> i64 {
    crate::platform::date_now() as i64
}

fn clock(time: Option<i64>) -> Option<SharedString> {
    time.map(|time| format_message_clock(time, now_ms(), Locale::En).into())
}

/// A run time with its digits in the code font.
fn duration_parts(ms: u64, cx: &App) -> Vec<gpui::Div> {
    let digits = cx.theme().typography.code_family.clone();
    format_run_duration(ms.try_into().unwrap_or(i64::MAX), Locale::En)
        .into_iter()
        .map(|part| {
            div()
                .flex_none()
                .whitespace_nowrap()
                .when(part.numeric, |run| run.font_family(digits.clone()))
                .child(part.text)
        })
        .collect()
}

fn action_button(
    id: SharedString,
    glyph: &'static str,
    color: impl Into<Hsla>,
    hover: impl Into<Hsla>,
) -> gpui::Stateful<gpui::Div> {
    let moves = Moves::on_press(&id);
    let color: Hsla = color.into();
    let hover: Hsla = hover.into();
    div()
        .id(id.clone())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(action_width()))
        .h(px(dsh_ui_prelude::touch::row(ACTION_BUTTON)))
        .rounded(px(8.0))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(live_mark(&id, glyph, moves, ACTION_MARK, color))
}

/// Copy control with the oracle's one-second "Copied" state.
fn copy_button(
    key: String,
    text: impl Into<SharedString>,
    color: impl Into<Hsla>,
    hover: impl Into<Hsla>,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let text = text.into();
    let label = cx.t(
        "common",
        if super::clip::copied(&key) {
            "copied"
        } else {
            "copy"
        },
    );
    action_button(key.clone().into(), super::clip::glyph(&key), color, hover)
        .relative()
        .child(hint(key.clone(), label, Side::Bottom).live())
        .on_click(move |_, window, cx| super::clip::copy(&key, text.to_string(), window, cx))
}

/// Space above the first message that a turn reads between two of its steps.
fn steering_gap(font_size: f32) -> f32 {
    dsh_ui_prelude::touch::pick(44.0, 20.0) + font_size - ChatPrefs::default().font_size
}

/// What the looks of the transcript's rows depend on besides the chat itself:
/// a column that leaves the text its width only moves them.
pub(super) fn rows_stamp(content_width: f32, column: f32, font_size: f32) -> u64 {
    let side = super::composer::text_side();
    let room = (column - 2.0 * side - super::composer::scroll_gutter()).min(content_width);
    super::stamp([content_width, room, font_size].map(f32::to_bits))
}

/// Render one transcript row inside the centred chat column.
pub(super) fn render_line(
    line: &ChatLine,
    index: usize,
    first: bool,
    last: bool,
    viewport_height: gpui::Pixels,
    content_width: f32,
    column: f32,
    font_size: f32,
    ground: Option<gpui::Hsla>,
    session: Option<&str>,
    hero: WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    #[cfg(test)]
    super::redraw_tests::note_line(line);
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::atomic::{AtomicBool, Ordering};

        crate::mark("content.live");
        static ACTIVATION_REQUESTED: AtomicBool = AtomicBool::new(false);
        if !ACTIVATION_REQUESTED.swap(true, Ordering::AcqRel) {
            let spawned = crate::transport::spawn_background(async {
                if let Err(error) =
                    crate::transport::call("desktop/activate", serde_json::json!({})).await
                {
                    log::debug!("desktop profile activation signal failed: {error}");
                }
            });
            if !spawned {
                ACTIVATION_REQUESTED.store(false, Ordering::Release);
            }
        }
    }
    let p = cx.theme().palette;
    // Oracle content type: 14/22 bubbles and 14/24 replies, scaled by size.
    let bubble_line = font_size + 8.0;
    let reply_line = font_size + dsh_ui_prelude::touch::pick(10.0, 8.0);
    let tertiary = p.alias_label_tertiary;
    let hover = p.alias_interactive_bg_hover;
    // Oracle ChatView scroller sides: composer clearance + 16px.
    let side = super::composer::text_side();
    let row = content_width.min((column - 2.0 * side).max(0.0));
    // Oracle `.userStack`: min(chat width * 0.702, 82% of the row).
    let stack_max = (content_width * 0.702).min(row * 0.82);
    let (top, body): (f32, AnyElement) = match line {
        ChatLine::GoalCommandInput(text) => (
            if first { 16.0 } else { 4.0 },
            goal_command_input_view(
                text,
                cx.global::<Catalog>().locale(),
                GoalCommandInputGeometry {
                    chat_content_width: Some(content_width),
                    parent_width: row,
                },
                |input, cx| {
                    let typography = &cx.theme().typography;
                    let mut command_font = gpui::font(typography.code_family.clone());
                    command_font.weight = FontWeight::MEDIUM;
                    let end = input.facts.commands[0].end;
                    let run = |len, font, color| gpui::TextRun {
                        len,
                        font,
                        color,
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let mut runs = vec![run(
                        end,
                        command_font,
                        p.alias_state_business_primary.into(),
                    )];
                    if input.text.len() > end {
                        runs.push(run(
                            input.text.len() - end,
                            gpui::font(typography.text_family.clone()),
                            p.alias_label_primary.into(),
                        ));
                    }
                    super::secrets::goal_text(input.text, runs, &typography.code_family)
                },
                cx,
            )
            .into_any_element(),
        ),
        ChatLine::Command {
            key,
            node,
            expanded,
        } => {
            let title = node
                .name
                .clone()
                .map(SharedString::from)
                .unwrap_or_else(|| cx.t("chat", "command.title"));
            let error = node.outcome.as_ref().is_some_and(|value| value.error);
            let text = node
                .outcome
                .as_ref()
                .and_then(|value| value.text.as_deref());
            let summary = text
                .map(|text| {
                    SharedString::from(text.split_whitespace().collect::<Vec<_>>().join(" "))
                })
                .unwrap_or_else(|| {
                    cx.t(
                        "chat",
                        match (&node.outcome, node.name.as_deref()) {
                            (None, Some("compact")) => "message.compaction.running",
                            (None, _) => "command.running",
                            (Some(_), _) if error => "command.failed",
                            _ => "command.done",
                        },
                    )
                });
            let color = if error {
                p.alias_state_error_primary
            } else {
                tertiary
            };
            let details = text.filter(|text| text.contains('\n'));
            let typ = super::steps::Type { body: font_size, session };
            let toggle = key.clone();
            let mut header = div()
                .id(SharedString::from(key.clone()))
                .relative()
                .flex()
                .items_center()
                .min_w_0()
                .h(px(font_size + 10.0))
                .text_size(px(font_size - 1.0))
                .text_color(tertiary)
                .child(
                    div().flex().flex_none().items_center().justify_center()
                        .size(px(16.0 + typ.delta())).mr(px(6.0))
                        .child(live_mark(
                            key,
                            if *expanded { "chevron-up-outline" } else { "api-outline" },
                            node.outcome.is_none(), 14.0, tertiary.into(),
                        )),
                )
                .child(gpui::unselectable(div().flex_none().child(title)))
                .child(
                    div()
                        .flex_none()
                        .size(px(2.0))
                        .rounded_full()
                        .mx(px(8.0))
                        .bg(p.alias_label_caption),
                )
                .child(truncated(summary).text_color(color));
            if details.is_some() {
                let hero = hero.clone();
                header = header
                    .cursor_pointer()
                    .child(
                        gpui::canvas(
                            |bounds, _, _| bounds,
                            |_, bounds, _, _| {
                                crate::diagnostics::set_command_disclosure_bounds(bounds);
                            },
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .on_click(move |event, _, cx| {
                        if super::selection::dragged(event) { return; }
                        let _ = hero.update(cx, |hero, cx| hero.toggle_turn(toggle.clone(), cx));
                    });
            }
            let disclosure = super::stream::of(&hero, cx).unwrap_or_default()
                .disclosure(key, *expanded && details.is_some());
            let body = div().relative().flex().flex_col().child(header).when_some(
                details.filter(|_| disclosure != super::stream::Disclosure::Closed),
                |root, details| {
                    let details = div()
                            .my(px(4.0))
                            .ml(px(4.0))
                            .border(px(0.5))
                            .border_color(p.alias_border_l1)
                            .rounded(px(radius::LG))
                            .bg(p.alias_markdown_code_block)
                            .font_family(cx.theme().typography.code_family.clone())
                            .text_size(px(cx.theme().typography.code_font_size))
                            .line_height(px(cx.theme().typography.code_font_size + 5.0))
                            .text_color(if error { color } else { p.alias_label_primary })
                            .child(super::tool_cards::capped(
                                format!("{key}:details"),
                                260.0,
                                div().px(px(16.0)).py(px(12.0)).child(details.to_owned()),
                                cx,
                            ));
                    let body = super::work_gutter::body(details, key, typ, true, expanded.then_some(&hero), cx);
                    root.child(super::steps::disclosure_body(body, disclosure))
                },
            );
            (if first { 16.0 } else { 4.0 }, body.into_any_element())
        }
        ChatLine::Compact {
            key,
            marker,
            fallback,
            expanded,
        } => {
            let summary = match (marker.shadowed_item_count, marker.shadowed_token_count) {
                (Some(items), Some(tokens)) => cx.t_with(
                    "chat",
                    "message.compaction.completed",
                    &[
                        ("items", &items.to_string()),
                        // Oracle `CompactionItem` interpolates the raw count.
                        ("tokens", &tokens.to_string()),
                    ],
                ),
                _ => fallback
                    .as_ref()
                    .map(|text| SharedString::from(text.clone()))
                    .unwrap_or_else(|| cx.t("chat", "message.compaction.landed")),
            };
            let open = *expanded;
            let owner = hero.upgrade();
            let state = owner
                .as_ref()
                .and_then(|entity| entity.read(cx).panels.compaction_state(marker.seq));
            let typ = super::steps::Type { body: font_size, session };
            let height = 24.0 + typ.delta();
            let hot = super::steps::hot(&key);
            let mut control = div()
                .id(SharedString::from(key.clone()))
                .group(SharedString::from(key.clone()))
                .relative()
                .flex()
                .items_center()
                .w_full()
                .min_w_0()
                .h(px(height))
                .rounded(px(radius::SM))
                .text_size(px(font_size - 1.0))
                .line_height(px(height))
                .text_color(if hot {
                    p.alias_label_secondary
                } else {
                    tertiary
                })
                .on_hover(super::steps::track_hover(&key))
                .child(super::steps::leading(
                    &key,
                    "api-outline",
                    open,
                    hot,
                    true,
                    tertiary.into(),
                    typ,
                ))
                .child(
                    div()
                        .flex_none()
                        .child(cx.t("chat", "message.compaction.commandTitle")),
                )
                .child(
                    div()
                        .flex_none()
                        .size(px(2.0))
                        .mx(px(8.0))
                        .rounded_full()
                        .bg(p.alias_label_caption),
                )
                .child(truncated(summary).flex_1())
                .child(
                    gpui::canvas(
                        |bounds, _, _| bounds,
                        |_, bounds, _, _| crate::diagnostics::set_compaction_bounds(bounds),
                    )
                    .absolute()
                    .inset_0(),
                );
            let action = cx.t("chat", "message.compaction.open");
            let seq = marker.seq;
            let summary_event_seq = marker.summary_event_seq;
            let toggle_key = key.clone();
            let toggle_hero = hero.clone();
            control = control
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .when_some(summary_event_seq, |control, summary_seq| {
                    let sidebar = hero.clone();
                    control.child(
                        div()
                            .id(SharedString::from(format!("compact-sidebar-{seq}")))
                            .relative()
                            .ml_auto()
                            .mr(px(4.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(22.0))
                            .hit_slop(dsh_ui_prelude::touch::slop(22.0), dsh_ui_prelude::touch::slop(22.0))
                            .rounded(px(radius::SM))
                            .cursor_pointer()
                            .hover(move |style| style.bg(hover))
                            .on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                let _ = sidebar.update(cx, |hero, cx| {
                                    hero.open_compaction_summary(seq, summary_seq, window, cx)
                                });
                            })
                            .child(icon("panel-right-outline").size(14.0))
                            .child(
                                hint(format!("compact-hint-{seq}"), action, Side::Top).delay(200),
                            ),
                    )
                })
                .on_click(move |event, window, cx| {
                    if super::selection::dragged(event) { return; }
                    let _ = toggle_hero.update(cx, |hero, cx| {
                        hero.toggle_turn(toggle_key.clone(), cx);
                        if !open && let Some(summary_seq) = summary_event_seq {
                            hero.load_compaction_summary(seq, summary_seq, false, window, cx);
                        }
                    });
                });
            let disclosure = super::stream::of(&hero, cx).unwrap_or_default().disclosure(key, open);
            let detail = (disclosure != super::stream::Disclosure::Closed).then(|| {
                let content = if state.is_some_and(|state| state.opening) {
                    div()
                        .text_color(p.alias_label_tertiary)
                        .child(cx.t("chat", "message.compaction.running"))
                        .into_any_element()
                } else if let Some(text) = state.and_then(|state| state.text.as_ref()) {
                    super::md::render_compact(text, &key, true, None, cx)
                } else {
                    div()
                        .text_color(p.alias_state_error_primary)
                        .child(
                            state
                                .and_then(|state| state.failure.clone())
                                .unwrap_or_else(|| cx.t("chat", "message.compaction.notFound")),
                        )
                        .into_any_element()
                };
                let body = div()
                    .pl(px(22.0 + typ.delta()))
                    .py(px(4.0))
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(typ.secondary()))
                    .line_height(px(typ.secondary() + 7.0))
                    .text_color(p.alias_label_tertiary)
                    .child(content);
                let body = super::work_gutter::body(body, key, typ, false, open.then_some(&hero), cx);
                super::steps::disclosure_body(body, disclosure)
            });
            let body = div()
                .relative()
                .flex()
                .flex_col()
                .py(px(2.0))
                .child(gpui::unselectable(control))
                .children(detail);
            (if first { 16.0 } else { 2.0 }, body.into_any_element())
        }
        ChatLine::User {
            key,
            text,
            attached,
            time,
            earlier,
            steering,
            waiting,
            gap,
        } => {
            let copy = text.clone();
            let group = SharedString::from(format!("{key}:user"));
            let part = flight::part(key, text, *time);
            let flying = part == flight::Part::Flying;
            let shown = !flying && (!*earlier || super::motion::over_area(&group));
            let actions_key = format!("{group}:actions");
            let body = div()
                .id(group.clone())
                .on_hover(super::motion::track_area(group))
                .flex()
                .flex_col()
                .items_end()
                .child(
                    // Oracle `.userStack`: min(chat width * 0.702, 82% of the row).
                    div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap(px(8.0))
                        .min_w_0()
                        .children(super::message_images::row(
                            key, attached, session, stack_max, flying, &hero, cx,
                        ).map(gpui::unselectable))
                        .children((!text.is_empty()).then(|| {
                            let bubble = div()
                                .max_w(px(stack_max))
                                .px(px(flight::BUBBLE_PAD.0))
                                .py(px(flight::BUBBLE_PAD.1))
                                .rounded(px(flight::BUBBLE_RADIUS))
                                .when(!flying, |bubble| bubble.bg(p.specific_bubble))
                                .text_size(px(font_size))
                                .line_height(px(bubble_line))
                                .text_color(p.alias_label_primary)
                                .whitespace_normal()
                                .child({
                                    let hero = hero.clone();
                                    super::quotes::render_user(
                                        text,
                                        session,
                                        key,
                                        std::rc::Rc::new(move |file, window, cx| {
                                            let _ = hero.update(cx, |hero, cx| {
                                                hero.open_workspace_file(file.path, file.line, window, cx);
                                            });
                                        }),
                                        cx,
                                    )
                                })
                                .into_any_element();
                            if flying { flight::fly(bubble, p.specific_bubble.into()) } else { bubble }
                        })),
                )
                .child(super::motion::fading(
                    &actions_key,
                    shown,
                    80,
                    super::motion::EASE,
                    div()
                        .flex()
                        .items_center()
                        .gap(px(dsh_ui_prelude::touch::gap(8.0)))
                        .h(px(dsh_ui_prelude::touch::row(ACTION_BUTTON)))
                        .mt(px(dsh_ui_prelude::touch::gap(7.0)))
                        // A finger's wider button leaves the mark in line with the bubble.
                        .mr(px(dsh_ui_prelude::touch::pick(0.0, (ACTION_MARK - action_width()) / 2.0)))
                        .when_some(clock(*time), |row, time| {
                            row.child(gpui::unselectable(
                                div()
                                    .pr(px(dsh_ui_prelude::touch::gap(12.0)))
                                    .text_size(px(dsh_ui_prelude::touch::pick(13.0, 12.0)))
                                    .line_height(px(24.0))
                                    .text_color(tertiary)
                                    .child(time),
                            ))
                        })
                        .child(copy_button(
                            format!("{key}-copy"),
                            copy,
                            tertiary,
                            hover,
                            cx,
                        )),
                ))
                .into_any_element();
            let top = if let Some(gap) = gap {
                *gap
            } else if steering.is_some_and(|row| row.batch_start) {
                steering_gap(font_size)
            } else if first {
                16.0
            } else {
                4.0
            };
            // Rows still waiting on their turn are the locally echoed
            // just-sent messages: those spring in; history rows mount still.
            let body = if *waiting && part == flight::Part::None {
                super::motion::message_enter(
                    gpui::SharedString::from(format!("{key}:send")),
                    div().child(body),
                )
            } else {
                body
            };
            (top, body)
        }
        ChatLine::Answers { key, top, answers } => {
            let bubble = div()
                .max_w(px(stack_max))
                .px(px(16.0))
                .py(px(10.0))
                .rounded(px(radius::XL))
                .bg(p.specific_bubble)
                .text_size(px(font_size))
                .line_height(px(bubble_line))
                .text_color(p.alias_label_primary)
                .whitespace_normal();
            let questions = &answers.pairs.questions;
            let mut copy = Vec::with_capacity(questions.len());
            let bubble = if questions.is_empty() {
                copy.push(answers.text.to_string());
                bubble.child(answers.text.clone())
            } else {
                bubble
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .children(questions.iter().map(|question| {
                        let header = question
                            .header
                            .clone()
                            .filter(|header| !header.is_empty() && *header != question.question);
                        let values = question_reply_values(&answers.pairs, &question.id).join(", ");
                        let heading = match &header {
                            Some(header) => format!("{header} — {}", question.question),
                            None => question.question.clone(),
                        };
                        let (answer, copied) = if values.is_empty() {
                            let skipped = cx.t("question", "reply.skipped").to_string();
                            (skipped.clone(), skipped)
                        } else {
                            let label = cx.t("question", "reply.answerLabel");
                            (values.clone(), format!("{label}{values}"))
                        };
                        copy.push(format!("{heading}\n{copied}"));
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.0))
                                    .text_color(p.alias_label_secondary)
                                    .children(header.map(|text| {
                                        div().text_size(px(font_size - 1.0)).child(text)
                                    }))
                                    .child(div().child(question.question.clone())),
                            )
                            .child(div().mt(px(4.0)).child(answer))
                    }))
            };
            let body = div()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(6.0))
                .child(bubble)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .h(px(28.0))
                        .pr(px(4.0))
                        .children(clock(answers.time).map(|time| {
                            gpui::unselectable(div()
                                .pr(px(4.0))
                                .text_size(px(13.0))
                                .line_height(px(24.0))
                                .text_color(tertiary)
                                .child(time))
                        }))
                        .child(copy_button(
                            format!("{key}-copy"),
                            copy.join("\n\n"),
                            tertiary,
                            hover,
                            cx,
                        )),
                )
                .into_any_element();
            (*top, body)
        }
        ChatLine::Trigger {
            key,
            trigger,
            expanded,
            gap,
        } => {
            let title = cx.t("chat", trigger.title.key());
            let moves = super::steps::on_arrival(key, &hero, cx);
            let mark = |color: gpui::Rgba| live_mark(key, trigger.glyph, moves, 14.0, color.into());
            let body = if trigger.compact {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .py(px(2.0))
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .text_color(tertiary)
                    .child(mark(tertiary))
                    .child(gpui::unselectable(title))
                    .into_any_element()
            } else {
                let toggle = key.clone();
                let hover_fill = p.alias_turn_trigger_bg_hover;
                let tone = if super::steps::hot(key) {
                    p.alias_label_secondary
                } else {
                    tertiary
                };
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .rounded(px(radius::XL))
                    .border(dsh_ui_prelude::components::hairline())
                    .border_color(p.alias_border_l1)
                    .bg(p.alias_turn_trigger_bg)
                    .hover(move |style| style.bg(hover_fill))
                    .child(gpui::unselectable(
                        div()
                            .id(SharedString::from(key.clone()))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .px(px(16.0))
                            .py(px(12.0))
                            .cursor_pointer()
                            .text_color(tone)
                            .on_hover(super::steps::track_hover(key))
                            .on_click(move |event, _, cx| {
                                if super::selection::dragged(event) { return; }
                                let toggle = toggle.clone();
                                let _ = hero.update(cx, |hero, cx| hero.toggle_turn(toggle, cx));
                            })
                            .child(mark(tone))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(14.0))
                                    .line_height(px(18.0))
                                    .child(title),
                            )
                            .children(
                                clock(trigger.time)
                                    .map(|time| div().flex_none().text_size(px(12.0)).line_height(px(18.0)).child(time)),
                            )
                            .child(
                                super::motion::turning_chevron(&key, *expanded, 180, 12.0, tone),
                            ),
                    ))
                    .when(*expanded, |card| {
                        card.child(
                            div()
                                .pl(px(40.0))
                                .pr(px(16.0))
                                .pb(px(12.0))
                                .text_size(px(12.0))
                                .line_height(px(18.0))
                                .child(gpui::unselectable(
                                    div()
                                        .my(px(8.0))
                                        .text_color(p.alias_label_secondary)
                                        .child(cx.t("chat", "message.trigger.explanation")),
                                ))
                                .child(super::tool_cards::capped(
                                    format!("{key}:text"),
                                    240.0,
                                    div()
                                        .whitespace_normal()
                                        .text_color(p.alias_label_secondary)
                                        .child(trigger.text.clone()),
                                    cx,
                                )),
                        )
                    })
                    .into_any_element()
            };
            (*gap, body)
        }
        ChatLine::Inherited { .. } => {
            let label = cx.t("chat", "message.inheritedHistory");
            let body = div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .pt(px(2.0))
                .pb(px(20.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(16.0))
                        .h(px(0.5))
                        .bg(p.alias_border_l2),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .min_w_0()
                        .text_color(tertiary)
                        .child(icon("branch-outline").size(14.0).color(tertiary))
                        .child(truncated(label).text_size(px(13.0)).line_height(px(24.0))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(16.0))
                        .h(px(0.5))
                        .bg(p.alias_border_l2),
                )
                .into_any_element();
            (16.0, body)
        }
        ChatLine::Plans { plans, after_card } => (
            super::action_cards::top(*after_card, 16.0),
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .children(plans.iter().map(|plan| {
                    let hero = hero.clone();
                    let plan = plan.clone();
                    div()
                        .id(plan.call_id.clone())
                        .tab_index(0)
                        .flex()
                        .items_center()
                        .w_full()
                        .min_w_0()
                        .h(px(60.0))
                        .px(px(10.0))
                        .py(px(8.0))
                        .gap(px(10.0))
                        .rounded(px(radius::LG))
                        .border(dsh_ui_prelude::components::hairline())
                        .border_color(p.alias_border_l1)
                        .bg(p.alias_card_fill)
                        .text_color(p.alias_label_primary)
                        .cursor_pointer()
                        .hover(move |style| style.bg(p.alias_card_fill_hover))
                        .focus(move |style| style.border_color(p.alias_state_business_primary))
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(40.0))
                                .rounded(px(10.0))
                                .border(dsh_ui_prelude::components::hairline())
                                .border_color(p.alias_border_l1)
                                .bg(p.alias_card_tile_fill)
                                .child(
                                    FileTypeIcon::kind(FileTypeKind::Markdown)
                                        .size(20.0)
                                        .render(cx),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.0))
                                .child(
                                    truncated(plan.title.clone())
                                        .text_size(px(13.0))
                                        .line_height(px(20.0))
                                        .font_weight(FontWeight::MEDIUM),
                                )
                                .child(
                                    truncated(cx.t("plan", "preview.document"))
                                        .text_size(px(10.0))
                                        .line_height(px(16.0))
                                        .text_color(tertiary),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .h(px(28.0))
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(radius::SM))
                                .border(dsh_ui_prelude::components::hairline())
                                .border_color(p.alias_border_l3)
                                .bg(p.alias_button_floating_fill)
                                .text_size(px(12.0))
                                .line_height(px(18.0))
                                .child(cx.t("plan", "preview.action")),
                        )
                        .on_click(move |_, window, cx| {
                            let _ = hero.update(cx, |hero, cx| {
                                hero.open_plan_tab(plan.markdown.clone(), window, cx);
                            });
                        })
                }))
                .into_any_element(),
        ),
        ChatLine::Presented {
            key,
            files,
            all,
            host,
            views,
            after_card,
        } => {
            const COLLAPSED_COUNT: usize = 4;
            let host_usable = host.usable();
            let single = files.len() == 1;
            let foldable = files.len() > COLLAPSED_COUNT;
            let shown = if foldable && !*all {
                &files[..COLLAPSED_COUNT]
            } else {
                &files[..]
            };
            let card = |file: &PresentedFile, ix: usize| {
                let name = file
                    .path
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                let extension = name
                    .rsplit_once('.')
                    .map(|(_, extension)| extension.to_uppercase())
                    .unwrap_or_default();
                let status = file
                    .description
                    .as_deref()
                    .map(|text| strip_trailing_parenthetical(text).to_owned())
                    .filter(|text| !text.is_empty())
                    .map(SharedString::from)
                    .unwrap_or_else(|| {
                        if extension.is_empty() {
                            cx.t("deliverables", "presented.file")
                        } else {
                            extension.into()
                        }
                    });
                let view = views.get(ix).cloned();
                let directory = matches!(
                    host,
                    super::presented::HostState::Ready { file_manager, .. } if file_manager == "directory"
                );
                let phase = view.as_ref().and_then(|view| view.phase);
                let status = match phase {
                    Some(phase) => cx.t("deliverables", phase.key(directory)),
                    None => status,
                };
                let status_error = phase.is_some_and(|phase| phase.is_error());
                let hover_status = cx.t("deliverables", "presented.preview");
                let path = file.path.to_string();
                let open_hero = hero.clone();
                let menu_hero = hero.clone();
                let context_hero = hero.clone();
                let context_url = view
                    .as_ref()
                    .map(|view| view.url.clone())
                    .unwrap_or_default();
                let context_path = path.clone();
                let path_for_menu = path.clone();
                div()
                    .id(SharedString::from(format!("{key}:{ix}")))
                    .group(SharedString::from(format!("{key}:{ix}:card")))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .min_w_0()
                    .h(px(60.0))
                    .relative()
                    .px(px(10.0))
                    .py(px(8.0))
                    .overflow_hidden()
                    .rounded(px(radius::LG))
                    .border(dsh_ui_prelude::components::hairline())
                    .border_color(p.alias_border_l1)
                    .bg(p.alias_card_fill)
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_card_fill_hover))
                    .w_full()
                    .on_click(move |_, window, cx| {
                        let path = path.clone();
                        let _ = open_hero.update(cx, |hero, cx| {
                            hero.open_workspace_path(path, window, cx);
                        });
                    })
                    .on_mouse_down(gpui::MouseButton::Right, move |event, window, cx| {
                        let menu = super::presented::MenuState {
                            url: context_url.clone(),
                            path: context_path.clone(),
                            point: event.position
                                + gpui::point(px(0.0), px(super::object_menu::CLEARANCE)),
                            context: true,
                        };
                        let _ = context_hero.update(cx, |hero, cx| {
                            hero.open_present_menu(menu, cx);
                        });
                    })
                    .child(
                        gpui::canvas(
                            |_, _, _| (),
                            |bounds, (), _, _| crate::diagnostics::presented_card_bounds(bounds),
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(40.0))
                            .rounded(px(10.0))
                            .border(dsh_ui_prelude::components::hairline())
                            .border_color(p.alias_border_l1)
                            .bg(p.alias_card_tile_fill)
                            .child(
                                FileTypeIcon::path(file.path.to_string())
                                    .size(20.0)
                                    .render(cx),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.0))
                            .child(
                                truncated(name)
                                    .text_size(px(13.0))
                                    .line_height(px(20.0))
                                    .font_weight(FontWeight::MEDIUM),
                            )
                            .child(
                                div()
                                    .relative()
                                    .h(px(16.0))
                                    .text_size(px(10.0))
                                    .line_height(px(16.0))
                                    .text_color(if status_error {
                                        p.alias_state_error_primary
                                    } else {
                                        tertiary
                                    })
                                    .child(
                                        div()
                                            .absolute()
                                            .inset_0()
                                            .when(phase.is_none(), |layer| {
                                                layer.group_hover(
                                                    SharedString::from(format!("{key}:{ix}:card")),
                                                    |style| style.invisible(),
                                                )
                                            })
                                            .child(truncated(status)),
                                    )
                                    .when(phase.is_none(), |status_row| {
                                        status_row.child(
                                            div()
                                                .absolute()
                                                .inset_0()
                                                .invisible()
                                                .group_hover(
                                                    SharedString::from(format!("{key}:{ix}:card")),
                                                    |mut style| {
                                                        style.visibility =
                                                            Some(gpui::Visibility::Visible);
                                                        style
                                                    },
                                                )
                                                .child(truncated(hover_status)),
                                        )
                                    }),
                            ),
                    )
                    .when(host_usable, |card| {
                        let url = view
                            .as_ref()
                            .map(|view| view.url.clone())
                            .unwrap_or_default();
                        let apps = view.as_ref().and_then(|view| view.apps.clone());
                        card.child(super::open_target::open_target(
                            super::open_target::OpenTarget {
                                key: format!("present-{ix}"),
                                target: &url,
                                path: &path_for_menu,
                                apps: apps.as_ref(),
                                busy: phase.is_some_and(|phase| {
                                    matches!(
                                        phase,
                                        super::presented::Phase::Opening
                                            | super::presented::Phase::Revealing
                                    )
                                }),
                                large: false,
                            },
                            menu_hero.clone(),
                            cx,
                        ))
                    })
            };
            let toggle_key = key.clone();
            let toggle_hero = hero.clone();
            let toggle_label = if *all {
                cx.t("deliverables", "presented.collapse")
            } else {
                cx.t_with(
                    "deliverables",
                    "presented.all",
                    &[("count", &files.len().to_string())],
                )
            };
            let retry_hero = hero.clone();
            let status_line: Option<AnyElement> = match host {
                super::presented::HostState::Error => Some(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_secondary)
                        .child(cx.t("deliverables", "presented.hostError"))
                        .child(
                            div()
                                .id(SharedString::from(format!("{key}:host-retry")))
                                .flex()
                                .items_center()
                                .h(px(24.0))
                                .px(px(8.0))
                                .rounded(px(radius::MD))
                                .border(dsh_ui_prelude::components::hairline())
                                .border_color(p.alias_border_l3)
                                .text_color(p.alias_label_primary)
                                .cursor_pointer()
                                .hover(move |style| style.bg(hover))
                                .on_click(move |_, window, cx| {
                                    let _ = retry_hero
                                        .update(cx, |hero, cx| hero.retry_present_host(cx));
                                })
                                .child(cx.t("deliverables", "presented.retry")),
                        )
                        .into_any_element(),
                ),
                super::presented::HostState::Ready {
                    available: false, ..
                } => Some(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_secondary)
                        .child(cx.t("deliverables", "presented.unavailable"))
                        .into_any_element(),
                ),
                _ => None,
            };
            let body = div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .children(status_line)
                .child(
                    div()
                        .grid()
                        .grid_cols(if single { 1 } else { 2 })
                        .gap(px(10.0))
                        .children(
                            shown
                                .iter()
                                .enumerate()
                                .map(|(ix, file)| div().w_full().min_w_0().child(card(file, ix))),
                        ),
                )
                .when(foldable, |column| {
                    column.child(
                        div().flex().justify_center().child(
                            div()
                                .id(SharedString::from(format!("{key}:toggle")))
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .px(px(11.0))
                                .py(px(1.0))
                                .rounded(px(radius::SM))
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .line_height(px(18.0))
                                .text_color(tertiary)
                                .hover(move |style| style.bg(hover))
                                .on_click(move |_, _, cx| {
                                    let key = toggle_key.clone();
                                    let _ = toggle_hero
                                        .update(cx, |hero, cx| hero.toggle_turn(key, cx));
                                })
                                .child(toggle_label)
                                .child(
                                    super::motion::turning_chevron(&format!("{key}:all"), *all, 180, 14.0, tertiary),
                                ),
                        ),
                    )
                })
                .into_any_element();
            (super::action_cards::top(*after_card, 16.0), body)
        }
        ChatLine::Disclosure { failed: true, .. } => {
            let body = div()
                .flex()
                .items_center()
                .h(px(font_size + 19.0))
                .pb(px(8.0))
                .border(dsh_ui_prelude::components::hairline())
                .border_t_0()
                .border_l_0()
                .border_r_0()
                .border_color(p.alias_border_l2)
                .text_size(px(font_size))
                .line_height(px(font_size + 10.0))
                .text_color(tertiary)
                .child(cx.t("chat", "message.turnProcess.failed"))
                .into_any_element();
            (16.0, body)
        }
        ChatLine::Retry {
            key,
            top,
            notice,
            expanded,
            grouped,
        } => {
            let activity::Notice::Retry {
                delay_ms,
                message,
                code,
                ..
            } = notice
            else {
                return div().into_any_element();
            };
            let failure = [
                (
                    "message.retry.delay",
                    cx.t_with(
                        "chat",
                        "duration.milliseconds",
                        &[("milliseconds", &delay_ms.round().to_string())],
                    )
                    .to_string(),
                ),
                (
                    "message.retry.failure",
                    failure_text(Some(code.as_str()), message, cx).to_string(),
                ),
            ]
            .map(|(label, text)| {
                labelled(&cx.t("chat", label), p.alias_label_secondary.into(), &text)
            });
            let typ = super::steps::Type { body: font_size, session };
            let row = super::steps::retry(key, notice, *expanded, *grouped, failure, typ, &hero, cx);
            (*top, row)
        }
        ChatLine::TurnError { code, message, .. } => {
            let stopped = matches!(code.as_deref(), Some("ACCOUNT_SIGNED_OUT" | "INTERRUPTED"));
            let body = div()
                .flex()
                .items_start()
                .gap(px(8.0))
                .py(px(2.0))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .child(
                    div()
                        .flex_none()
                        .mt(px(5.0))
                        .size(px(10.0))
                        .p(px(2.0))
                        .child(
                            div()
                                .size_full()
                                .rounded_full()
                                .bg(p.alias_state_error_primary),
                        ),
                )
                .child(div().flex_1().min_w_0().child(inline_title_message(
                    &cx.t(
                        "chat",
                        if stopped {
                            "message.taskStopped"
                        } else {
                            "message.turnError"
                        },
                    ),
                    p.alias_state_error_primary.into(),
                    &failure_text(code.as_deref(), message, cx),
                    p.alias_label_secondary.into(),
                )))
                .children(
                    code.clone()
                        .filter(|code| code != "INTERRUPTED")
                        .map(|code| {
                            div()
                                .flex_none()
                                .font_family(cx.theme().typography.code_family.clone())
                                .text_size(px(11.0))
                                .line_height(px(16.0))
                                .text_color(tertiary)
                                .child(code)
                        }),
                )
                .into_any_element();
            (if first { 16.0 } else { 4.0 }, body)
        }
        ChatLine::MaxTokens { .. } => {
            let body = div()
                .flex()
                .items_start()
                .gap(px(8.0))
                .py(px(2.0))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .child(
                    div()
                        .flex_none()
                        .mt(px(5.0))
                        .size(px(10.0))
                        .p(px(1.0))
                        .child(
                            div()
                                .size_full()
                                .rounded_full()
                                .bg(p.alias_state_warn_primary),
                        ),
                )
                .child(div().flex_1().min_w_0().child(inline_title_message(
                    &cx.t("chat", "message.maxTokens"),
                    p.alias_state_warn_primary.into(),
                    &cx.t("chat", "message.maxTokens.hint"),
                    p.alias_label_secondary.into(),
                )))
                .into_any_element();
            (if first { 16.0 } else { 5.0 }, body)
        }
        ChatLine::Disclosure {
            key,
            toggle,
            duration_ms,
            expanded,
            foldable,
            stopped,
            ..
        } => {
            let toggle = toggle.clone();
            let tone = if super::steps::hot(key) && *foldable {
                p.alias_label_secondary
            } else {
                tertiary
            };
            let body = div()
                .id(SharedString::from(key.clone()))
                .flex()
                .items_center()
                .h(px(font_size + 19.0))
                .pb(px(8.0))
                .text_size(px(font_size))
                .line_height(px(font_size + 10.0))
                .text_color(tone)
                .border(dsh_ui_prelude::components::hairline())
                .border_t_0()
                .border_l_0()
                .border_r_0()
                .border_color(p.alias_border_l2)
                .when(!stopped, |row| {
                    row.child(cx.t("chat", "message.turnProcess.took"))
                        .children(duration_parts(*duration_ms, cx))
                })
                .when(!stopped && *foldable, |row| {
                    row.cursor_pointer()
                        .on_hover(super::steps::track_hover(key))
                        .on_click(move |event, _, cx| {
                            if super::selection::dragged(event) { return; }
                            let toggle = toggle.clone();
                            let _ = hero.update(cx, |hero, cx| hero.toggle_turn(toggle, cx));
                        })
                        .child(
                            div()
                                .ml(px(4.0))
                                .child(super::motion::turning_chevron(key, *expanded, 100, 14.0, tone)),
                        )
                })
                .when(*stopped, |row| row.child(cx.t("chat", "message.stopped")))
                .into_any_element();
            (if *stopped { 14.0 } else { 15.0 }, body)
        }
        ChatLine::Step { top, member } => (
            *top,
            {
                let header = super::steps::row(member, super::steps::Type { body: font_size, session }, &hero, cx);
                match super::codex::original::preview(member, session, &hero, cx) {
                    Some(images) => div().flex().flex_col().child(header).child(images).into_any_element(),
                    None => header,
                }
            },
        ),
        ChatLine::Summary {
            key,
            top,
            kinds,
            live,
            expanded,
            members,
            ..
        } => (
            *top,
            {
                let summary = super::steps::group(
                &super::steps::Group {
                    key,
                    kinds,
                    live: live.as_ref(),
                    expanded: *expanded,
                    members,
                    selection_row: Some(index),
                },
                super::steps::Type { body: font_size, session },
                viewport_height,
                row,
                &hero,
                cx,
                );
                if members.iter().any(|m| !m.step.generated.is_empty()) {
                    div().flex().flex_col().child(summary)
                        .children(members.iter().filter(|m| !m.step.generated.is_empty()).filter_map(|m| {
                            super::codex::original::preview(m, session, &hero, cx)
                        })).into_any_element()
                } else { summary }
            },
        ),
        ChatLine::Live {
            key,
            started_at,
            divider,
        } => {
            let label = dsh_client_ui_core::chat::browser_transcript::browser_running_status_label(
                *started_at,
                now_ms(),
                cx.global::<Catalog>().locale(),
            );
            crate::diagnostics::set_running_status_label(&label);
            let color = p.alias_label_deep_diving;
            let row = div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .relative()
                .h(px(32.0 + font_size - ChatPrefs::default().font_size))
                .pt(px(4.0))
                .child(super::motion::fading(
                    &format!("{key}:divider"),
                    *divider,
                    160,
                    super::motion::EASE,
                    div()
                        .absolute()
                        .top(px(-4.0))
                        .left_0()
                        .right_0()
                        .h(dsh_ui_prelude::components::hairline())
                        .bg(running_divider(p.alias_border_l1, p.alias_border_l2)),
                ))
                .text_size(px(font_size - 2.0))
                .line_height(px(bubble_line))
                .text_color(color)
                .child(whale_tail(color, font_size, key))
                .child(morph(format!("{key}:label"), label.clone()).at_rest(shimmer_text(
                    label.into(),
                    p.alias_label_deep_diving_shimmer.into(),
                    SharedString::from(key.clone()),
                    true,
                )));
            (12.0, flight::pushed(row.into_any_element()))
        }
        ChatLine::Assistant {
            key,
            top,
            text,
            live,
            files,
            stopped,
        } => {
            let pace = super::stream::of(&hero, cx).and_then(|rows| rows.document(key, "", text, *live));
            let image_hero = hero.clone();
            // The width the row's padding leaves the reply text.
            let image_column = content_width
                .min((column - 2.0 * side - super::composer::scroll_gutter()).max(0.0));
            let image_session = session.map(str::to_owned);
            let mentions = super::md::Mentions {
                paths: files.clone(),
                omit_html: false,
                plugins: super::plugin_bridge::takes_code_blocks(session),
                // Oracle `pathImages`: a workspace path draws its file; other
                // URL goes through the Host's image proxy; other destinations keep
                // their alt text.
                image: Some(std::rc::Rc::new(move |dest, alt, cx| {
                    let session = image_session.as_deref()?;
                    let picture = if dest.contains("://") {
                        super::message_images::Picture::remote(dest)?
                    } else {
                        super::message_images::Picture::workspace(session, dest)?
                    };
                    Some(super::message_images::markdown_image(
                        &picture,
                        alt,
                        Some(session),
                        &image_hero,
                        image_column,
                        cx,
                    ))
                })),
                open: Some(std::rc::Rc::new(move |file, window, cx| {
                    let _ = hero.update(cx, |hero, cx| {
                        hero.open_workspace_file(file.path, file.line, window, cx);
                    });
                })),
            };
            (
                *top,
                div()
                    .text_size(px(font_size))
                    .line_height(px(reply_line))
                    .text_color(p.alias_label_primary)
                    .whitespace_normal()
                    .child(super::md::render_reply(text, key, &mentions, !*live, pace.as_ref(), ground, cx))
                    .when(*stopped, |reply| {
                        reply.child(
                            div().mt(px(16.0)).flex().child(
                                div()
                                    .px(px(6.0))
                                    .rounded(px(radius::SM))
                                    .bg(p.alias_interactive_bg_hover)
                                    .text_size(px(11.0))
                                    .line_height(px(18.0))
                                    .text_color(p.alias_label_tertiary)
                                    .child(cx.t("chat", "message.stopped")),
                            ),
                        )
                    })
                    .into_any_element(),
            )
        }
        ChatLine::Pictures { key, pictures } => (
            12.0,
            super::message_images::gallery(key, pictures, session, &hero, cx),
        ),
        ChatLine::ActionCard { card, after_card, .. } => super::action_cards::draw(card, *after_card, &hero, cx),
        ChatLine::Changes {
            key,
            files,
            unfolded,
            seq,
            turn,
        } => {
            let title = match files.as_slice() {
                [one] => cx.t_with(
                    "deliverables",
                    "changes.singleTitle",
                    &[(
                        "name",
                        dsh_client_ui_deliverables::units::u167a::wire::basename(&one.path),
                    )],
                ),
                many => cx.t_with(
                    "deliverables",
                    "changes.title",
                    &[("count", &many.len().to_string())],
                ),
            };
            let code_family = cx.theme().typography.code_family.clone();
            let counts =
                |added: u64, deleted: u64, uncounted: Option<&'static str>, size: f32| {
                    div()
                        .flex()
                        .flex_none()
                        .gap(px(6.0))
                        .text_size(px(size))
                        .font_family(code_family.clone())
                        .text_color(p.alias_label_tertiary)
                        .map(|row| match uncounted {
                            Some(key) => row.child(cx.t("deliverables", key)),
                            None => row
                                .child(div().text_color(p.alias_state_success_primary).child(
                                    cx.t_with(
                                        "deliverables",
                                        "changes.added",
                                        &[("count", &grouped(added))],
                                    ),
                                ))
                                .child(div().text_color(p.alias_state_error_primary).child(
                                    cx.t_with(
                                        "deliverables",
                                        "changes.deleted",
                                        &[("count", &grouped(deleted))],
                                    ),
                                )),
                        })
                };
            let added: u64 = files.iter().map(|file| file.added).sum();
            let deleted: u64 = files.iter().map(|file| file.deleted).sum();
            let single = files.len() == 1;
            let first = files
                .first()
                .map(|file| file.display.to_string())
                .unwrap_or_default();
            const FOLD: usize = 4;
            /// The card's 16px radius inside its hairline.
            const CARD_INNER_RADIUS: f32 = 15.5;
            let foldable = files.len() > FOLD;
            let shown = if foldable && !*unfolded {
                FOLD
            } else {
                files.len()
            };
            let listed = std::rc::Rc::new(files.clone());
            let open_diff = |id: String, index: usize, _name: SharedString| {
                let hero = hero.clone();
                let (seq, turn, listed) = (*seq, *turn, listed.clone());
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    let listed = listed.clone();
                    let _ = hero.update(cx, |hero, cx| {
                        hero.open_changes_review(seq, turn, index, listed, window, cx)
                    });
                    let _ = &id;
                }
            };
            let hover_diff = |index, path: SharedString| {
                let session = session.unwrap_or_default().to_owned();
                let seq = *seq;
                move |_: &mut Window, cx: &mut App| {
                    cx.new(|cx| {
                        super::panels::DiffHover::new(
                            session.clone(),
                            seq,
                            index,
                            path.clone(),
                            (row - 48.0).max(0.0),
                            cx,
                        )
                    })
                    .into()
                }
            };
            let diff_anchor = |source: gpui::Bounds<gpui::Pixels>, window: &Window| {
                let gap = px(8.0);
                let left = source.left() + px(24.0);
                let above = source.top() - gap - px(8.0);
                let below = window.viewport_size().height - source.bottom() - gap - px(8.0);
                if above >= below.min(px(super::panels::DIFF_PREVIEW_MAX_HEIGHT)) {
                    (gpui::point(left, source.top() - gap), true)
                } else {
                    (gpui::point(left, source.bottom() + gap), false)
                }
            };
            let header = div()
                .id("changes-header")
                .group("changes-header")
                .when_some(
                    files.first().filter(|_| single && session.is_some()),
                    |header, file| {
                        header.anchored_hoverable_tooltip(
                            hover_diff(0, file.path.clone()),
                            diff_anchor,
                        )
                    },
                )
                .child(
                    gpui::canvas(
                        |bounds, _, _| bounds,
                        |_, bounds, _, _| {
                            crate::diagnostics::changes_card_bounds(bounds);
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
                .relative()
                .cursor_pointer()
                // Overflow clips to a rectangle, so each edge fill is rounded.
                .map(|header| {
                    if single {
                        header.rounded(px(CARD_INNER_RADIUS))
                    } else {
                        header.rounded_t(px(CARD_INNER_RADIUS))
                    }
                })
                .bg(p.alias_card_fill)
                .hover(move |style| style.bg(p.alias_card_fill_hover))
                .on_click(open_diff(
                    String::new(),
                    0,
                    files.first().map(|f| f.display.clone()).unwrap_or_default(),
                ))
                .flex()
                .items_center()
                .gap(px(10.0))
                .h(px(60.0))
                .px(px(10.0))
                .py(px(8.0))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(40.0))
                        .rounded(px(10.0))
                        .bg(p.alias_card_tile_fill)
                        .border(dsh_ui_prelude::components::hairline())
                        .border_color(p.alias_border_l1)
                        .child(
                            if single {
                                dsh_client_ui_primitives::units::u129a::FileTypeIcon::path(first)
                            } else {
                                dsh_client_ui_primitives::units::u129a::FileTypeIcon::kind(
                                    dsh_client_ui_primitives::units::u129a::FileType::Code,
                                )
                            }
                            .size(20.0)
                            .render(cx),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            truncated(title)
                                .text_size(px(13.0))
                                .font_weight(FontWeight::MEDIUM)
                                .line_height(px(20.0))
                                .text_color(p.alias_label_primary),
                        )
                        .child(
                            div()
                                .relative()
                                .h(px(16.0))
                                .line_height(px(16.0))
                                .text_size(px(10.0))
                                .child(
                                    counts(
                                        added,
                                        deleted,
                                        files.first().filter(|_| single).and_then(|f| f.uncounted),
                                        10.0,
                                    )
                                    .group_hover("changes-header", |style| style.invisible()),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .invisible()
                                        .group_hover("changes-header", |style| style.visible())
                                        .text_color(tertiary)
                                        .child(cx.t("deliverables", "presented.preview")),
                                ),
                        ),
                );
            let rows = div()
                .flex()
                .flex_col()
                .border_t(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l2)
                .children(files.iter().enumerate().take(shown).map(|(ix, file)| {
                    div()
                        .id(SharedString::from(format!("changes-row-{ix}")))
                        .when(!foldable && ix + 1 == shown, |row| {
                            row.rounded_b(px(CARD_INNER_RADIUS))
                        })
                        .when(session.is_some(), |row| {
                            row.anchored_hoverable_tooltip(
                                hover_diff(ix, file.path.clone()),
                                diff_anchor,
                            )
                        })
                        .cursor_pointer()
                        .hover(move |style| style.bg(hover))
                        .on_click(open_diff(String::new(), ix, file.display.clone()))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .min_h(px(24.0))
                        .py(px(7.0))
                        .pl(px(14.0))
                        .pr(px(18.0))
                        .text_color(p.alias_label_tertiary)
                        .line_height(px(18.0))
                        .child(truncated(file.display.clone()).text_size(px(12.0)))
                        .child(counts(file.added, file.deleted, file.uncounted, 11.0))
                }));
            let fold = foldable.then(|| {
                let toggle = key.clone();
                let hero = hero.clone();
                let label = if *unfolded {
                    cx.t("deliverables", "changes.collapse")
                } else {
                    cx.t_with(
                        "deliverables",
                        "changes.all",
                        &[("count", &files.len().to_string())],
                    )
                };
                div()
                    .id("changes-fold")
                    .rounded_b(px(CARD_INNER_RADIUS))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .py(px(10.0))
                    .pl(px(14.0))
                    .pr(px(18.0))
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_tertiary)
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .on_click(move |_, _, cx| {
                        let toggle = toggle.clone();
                        let _ = hero.update(cx, |hero, cx| hero.toggle_turn(toggle, cx));
                    })
                    .child(label)
                    .child(
                        super::motion::turning_chevron(&format!("{key}:fold"), *unfolded, 180, 14.0, tertiary),
                    )
            });
            (
                16.0,
                div()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .rounded(px(16.0))
                    .border(dsh_ui_prelude::components::hairline())
                    .border_color(if single {
                        p.alias_border_l1
                    } else {
                        p.alias_border_l2
                    })
                    .bg(p.alias_bg_layer_1)
                    .child(header)
                    .when(!single, |card| card.child(rows))
                    .children(fold)
                    .into_any_element(),
            )
        }
        ChatLine::Error { text, .. } => (
            12.0,
            div()
                .text_size(px(14.0))
                .line_height(px(24.0))
                .text_color(p.alias_state_error_primary)
                .child(text.clone())
                .into_any_element(),
        ),
        ChatLine::Actions {
            after_card,
            key,
            copy_text,
            message_id,
            total_tokens,
            time,
            seq,
            feedback,
            usage: turn_usage,
            usage_open,
            hover_only,
        } => {
            let usage_key = format!("{}{USAGE_KEY_SUFFIX}", key.trim_end_matches(":actions"));
            let usage_hero = hero.clone();
            let panel_hero = hero.clone();
            let copy_text = copy_text.clone();
            let like_key = key.trim_end_matches(":actions").to_owned();
            let dislike_key = like_key.clone();
            let like_hero = hero.clone();
            let dislike_hero = hero.clone();
            let fork_seq = *seq;
            let mut usage_font = gpui::font(cx.theme().typography.text_family.clone());
            usage_font.features = gpui::FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]));
            let content_delta = font_size - ChatPrefs::default().font_size;
            let tokens = [("count", format_tokens(*total_tokens, Locale::En))];
            let tokens = cx.t_with("chat", "message.turnUsage.count", &tokens.each_ref().map(|(name, count)| (*name, count.as_str())));
            // A phone has room for the figure alone.
            let usage = if dsh_ui_prelude::touch::is() {
                tokens
            } else {
                cx.t_with("chat", "message.turnUsage.consumed", &[("total", &tokens)])
            };
            let reveal_group = SharedString::from(format!("{key}:reveal"));
            let finger = dsh_ui_prelude::touch::is();
            let buttons = dsh_ui_prelude::touch::row(ACTION_BUTTON);
            let actions = div()
                .flex()
                .items_center()
                // The first mark stands in line with the text above it.
                .ml(px((ACTION_MARK - action_width()) / 2.0))
                .gap(px(dsh_ui_prelude::touch::gap(8.0)))
                .map(|row| {
                    // On a phone the figures go below the buttons where the
                    // row is too narrow for both.
                    if finger { row.flex_wrap().min_h(px(buttons)) } else { row.h(px(ACTION_BUTTON + content_delta)) }
                })
                .child(
                    copy_button(format!("{key}-copy"), copy_text, tertiary, hover, cx).child(
                        gpui::canvas(
                            |_, _, _| (),
                            |bounds, (), _, _| {
                                crate::diagnostics::set_footer_copy_bounds(bounds);
                            },
                        )
                        .absolute()
                        .inset_0(),
                    ),
                )
                // rc.3 `MessageIconActions` places slot actions right after Copy.
                .children(super::read_aloud::reply_action(
                    key,
                    session,
                    message_id.as_deref(),
                    content_delta,
                    cx,
                ))
                .children(message_id.as_ref().and_then(|message_id| {
                    super::plugin_bridge::row_place(
                        "conversation.chat.assistant-actions",
                        &serde_json::json!({ "messageId": message_id }),
                        ACTION_BUTTON + content_delta,
                        8.0,
                        !*hover_only || super::motion::over_area(&reveal_group),
                    )
                }))
                .child(
                    action_button(
                        format!("{key}-like").into(),
                        if *feedback == Some(true) {
                            "like-fill"
                        } else {
                            "like-outline"
                        },
                        tertiary,
                        hover,
                    )
                    .on_click(move |_, _, cx| {
                        let key = like_key.clone();
                        super::live_mark::press(&format!("{key}:actions-like"));
                        let _ = like_hero.update(cx, |hero, cx| hero.set_feedback(key, true, cx));
                    }),
                )
                .child(
                    action_button(
                        format!("{key}-dislike").into(),
                        if *feedback == Some(false) {
                            "dislike-fill"
                        } else {
                            "dislike-outline"
                        },
                        tertiary,
                        hover,
                    )
                    .on_click(move |_, _, cx| {
                        let key = dislike_key.clone();
                        super::live_mark::press(&format!("{key}:actions-dislike"));
                        let _ =
                            dislike_hero.update(cx, |hero, cx| hero.set_feedback(key, false, cx));
                    }),
                )
                .child(
                    action_button(
                        format!("{key}-branch").into(),
                        "branch-outline",
                        Hsla::from(tertiary).alpha(if fork_seq.is_some() { 1.0 } else { 0.4 }),
                        if fork_seq.is_some() {
                            Hsla::from(hover)
                        } else {
                            gpui::transparent_black()
                        },
                    )
                    .relative()
                    .child(hint(
                        format!("{key}-branch"),
                        cx.t(
                            "chat",
                            if fork_seq.is_some() {
                                "message.branch"
                            } else {
                                "message.branchUnavailable"
                            },
                        ),
                        Side::Bottom,
                    ))
                    .when_some(fork_seq, |button, fork_seq| {
                        button
                            .relative()
                            .child(
                                gpui::canvas(
                                    |bounds, _, _| bounds,
                                    move |_, bounds, _, _| {
                                        crate::diagnostics::branch_button_bounds(fork_seq, bounds);
                                    },
                                )
                                .absolute()
                                .inset_0(),
                            )
                            .on_click(move |_, window, cx| {
                                let _ = hero.update(cx, |hero, cx| {
                                    hero.fork_session(Some(fork_seq), window, cx);
                                });
                            })
                    }),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(dsh_ui_prelude::touch::pick(8.0, 2.0)))
                        .children(turn_usage.as_ref().map(|_| {
                            div()
                                .relative()
                                .ml(px(dsh_ui_prelude::touch::gap(8.0)))
                                .child(
                                    div()
                                        .id(SharedString::from(usage_key.clone()))
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .h(px(ACTION_BUTTON + content_delta))
                                        .px(px(8.0))
                                        .rounded(px(radius::SM))
                                        .font(usage_font)
                                        .text_size(px(12.0 + content_delta))
                                        .line_height(px(24.0 + content_delta))
                                        .text_color(tertiary)
                                        .when(turn_usage.is_some(), |pill| {
                                            let toggle_key = usage_key.clone();
                                            pill.cursor_pointer()
                                                .hover(move |style| style.bg(hover))
                                                .when(*usage_open, |pill| pill.bg(hover))
                                                .on_click(move |event, _, cx| {
                                                    if super::press::closed_by(TURN_USAGE, event) {
                                                        return;
                                                    }
                                                    let toggle_key = toggle_key.clone();
                                                    let _ = usage_hero.update(cx, |hero, cx| {
                                                        hero.toggle_turn(toggle_key, cx)
                                                    });
                                                })
                                        })
                                        .child(live_mark(
                                            &usage_key,
                                            "database-outline",
                                            super::steps::on_arrival(key, &panel_hero, cx),
                                            15.0 + content_delta,
                                            tertiary.into(),
                                        ))
                                        .child(usage),
                                )
                                .when_some(
                                    turn_usage.as_ref().filter(|_| *usage_open),
                                    |anchor, usage| {
                                        anchor.child(
                                            div().absolute().top(px(-8.0)).left_0().child(
                                                gpui::deferred(
                                                    gpui::anchored()
                                                        .anchor(gpui::Corner::BottomLeft)
                                                        .snap_to_window_with_margin(px(12.0))
                                                        .child(super::motion::menu("turn-usage", usage_panel(
                                                            usage,
                                                            usage_key.clone(),
                                                            panel_hero.clone(),
                                                            cx,
                                                        ))),
                                                )
                                                .with_priority(2),
                                            ),
                                        )
                                    },
                                )
                        }))
                        .children(clock(*time).map(|time| {
                            div()
                                .text_size(px(12.0))
                                .line_height(px(24.0))
                                .text_color(tertiary)
                                .when(turn_usage.is_none(), |clock| clock.ml(px(8.0)))
                                .child(time)
                        })),
                );
            (
                match (*after_card, finger) {
                    (true, false) => 20.0,
                    (false, false) => 16.0,
                    (true, true) => 8.0,
                    (false, true) => 4.0,
                },
                div()
                    .id(reveal_group.clone())
                    .on_hover(super::motion::track_area(reveal_group.clone()))
                    .child(super::motion::fading(
                        &format!("{reveal_group}:actions"),
                        !*hover_only || super::motion::over_area(&reveal_group),
                        80,
                        super::motion::EASE,
                        actions,
                    ))
                    .into_any_element(),
            )
        }
    };
    div()
        .w_full()
        .flex()
        .justify_center()
        .pl(px(side))
        .pr(px(side + super::composer::scroll_gutter()))
        .pt(px(top))
        .pb(px(if last { 16.0 } else { 0.0 }))
        .child(div().w(px(content_width)).max_w_full().child(body))
        .into_any_element()
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SessionStats {
    #[serde(default)]
    turns: u64,
    #[serde(default)]
    steps: u64,
    #[serde(default)]
    llm_ms: u64,
    #[serde(default)]
    tool_ms: u64,
    #[serde(default)]
    ttft_ms: u64,
    #[serde(default)]
    ttft_steps: u64,
    #[serde(default)]
    decode_ms: u64,
    #[serde(default)]
    decode_tokens: u64,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TokenUsage {
    #[serde(default)]
    uncached_input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_read_tokens: u64,
    #[serde(default)]
    cache_write_tokens: u64,
}

#[derive(Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(super) struct ModelRef {
    pub(super) provider: String,
    pub(super) model: String,
    #[serde(default)]
    pub(super) reasoning_effort: Option<String>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ModelSelection {
    #[serde(default)]
    pub(super) last_used: Option<ModelRef>,
    #[serde(default)]
    pub(super) next: Option<ModelRef>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Permissions {
    #[serde(default)]
    pub(super) current_value: Option<String>,
}

/// The `session/projections` values the conversation chrome reads.
#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ProjectionValues {
    #[serde(default, deserialize_with = "super::queue_resume::read_waiting")]
    pub(super) inbox: Option<super::queue_resume::Waiting>,
    #[serde(default)]
    pub(super) working_directory: Option<String>,
    #[serde(default)]
    session_stats: Option<SessionStats>,
    #[serde(default)]
    token_usage: Option<TokenUsage>,
    #[serde(default)]
    context_pressure: Option<ContextPressureProjection>,
    #[serde(default)]
    context_breakdown: Option<ContextBreakdown>,
    /// What Claude Code counts in a chat with Claude, asked for on its own.
    #[serde(skip)]
    pub(super) claude_context: Option<std::rc::Rc<ClaudeContext>>,
    #[serde(default)]
    pub(super) model_selection: Option<ModelSelection>,
    #[serde(default)]
    pub(super) permissions: Option<Permissions>,
    #[serde(default)]
    pub(super) image_limits: Option<super::image_limits::ImageLimits>,
    #[serde(default)]
    pub(super) agent_team: Option<super::team::TeamProjection>,
    /// `None` in a chat where nobody chose.
    #[serde(default)]
    pub(super) claude_ultracode: Option<bool>,
    #[serde(default)]
    pub(super) agent_preset: Option<String>,
    #[serde(default)]
    pub(super) agent_preset_selectable: Option<bool>,
    #[serde(default)]
    pub(super) session_list_metadata: Option<serde_json::Value>,
    #[serde(default)]
    pub(super) todos: Option<Vec<super::dock::TodoItem>>,
    #[serde(default)]
    pub(super) plan: Option<super::dock::PlanProjection>,
    #[serde(default)]
    pub(super) goal: Option<super::dock::GoalProjection>,
    /// Cards the model offered. A value this version cannot read counts as none.
    #[serde(default, deserialize_with = "super::action_cards::read_view")]
    pub(super) action_cards: Option<std::rc::Rc<super::action_cards::View>>,
    /// The `timeline` face, read on its own from the wire values: its view
    /// rejects unknown fields, and a mismatch must not drop the other values.
    #[serde(skip)]
    pub(super) timeline: Option<std::rc::Rc<dsh_experimental_timeline::units::u053b::records::TimelineView>>,
}

impl ProjectionValues {
    pub(super) fn model(&self) -> Option<&ModelRef> {
        let selection = self.model_selection.as_ref()?;
        selection.next.as_ref().or(selection.last_used.as_ref())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ComposerStat {
    Activity,
    Usage,
    Context,
    /// The context panel with its list of sizes.
    ContextSizes,
}

const CONTEXT_METER: &str = "composer-context";
const STAT_ITEMS: [&str; 3] = ["activity", "usage", "context"];

/// Room between the figures below the message box. The narrowest phones need
/// it for the figures themselves.
fn stat_gap() -> f32 {
    dsh_ui_prelude::touch::pick(12.0, 2.0)
}

thread_local! {
    /// The figures each chat showed last, for those that are on their way out.
    static LAST_STATS: std::cell::RefCell<HashMap<gpui::EntityId, ProjectionValues>> =
        std::cell::RefCell::default();
}

fn stat_item(hero: &WeakEntity<Hero>, name: &str) -> SharedString {
    format!("{}:stat-{name}", hero.entity_id()).into()
}

/// The page shows no chat, so the figures of the next one come in anew.
pub(super) fn forget_stats(hero: &WeakEntity<Hero>) {
    if LAST_STATS.with_borrow_mut(|all| all.remove(&hero.entity_id())).is_some() {
        for name in STAT_ITEMS.into_iter().chain(["ring"]) {
            super::motion::forget(&stat_item(hero, name));
        }
    }
}

/// The figures below the message box.
#[derive(Default)]
struct Stats {
    items: [Option<AnyElement>; 3],
    activity_dialog: bool,
    usage_dialog: bool,
}

/// The shared occupancy ring and its click-open breakdown panel.
fn context_meter(
    values: &ProjectionValues,
    open: bool,
    sizes: Sizes,
    viewport: PopoverViewport,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    let claude = values.claude_context.as_ref();
    let pressure = claude
        .map(|context| context.pressure())
        .or(values.context_pressure)
        .filter(|pressure| pressure.context_window.is_some_and(|window| window > 0))?;
    let state = ContextMeterState {
        pressure: Some(pressure),
        breakdown: values.context_breakdown,
        open,
    };
    let owner = hero.clone();
    let dispatch: ContextMeterDispatch = std::rc::Rc::new(move |gesture, window, cx| {
        let at = window.mouse_position();
        let next = match gesture {
            ContextMeterGesture::Close => {
                super::press::dismissed(CONTEXT_METER, at);
                None
            }
            ContextMeterGesture::Toggle if super::press::closed_at(CONTEXT_METER, at) => return,
            ContextMeterGesture::Toggle => (!open).then_some(ComposerStat::Context),
        };
        let _ = owner.update(cx, |hero, cx| {
            let shown = [ComposerStat::Context, ComposerStat::ContextSizes].map(Some);
            if next.is_some() || shown.contains(&hero.turn.composer_stat) {
                hero.set_composer_stat(next, window, cx);
            }
        });
    });
    let locale = cx.global::<dsh_ui_prelude::locale::Catalog>().locale();
    let percent = state.occupancy()?.percent as f32;
    let palette = cx.theme().palette;
    let (track, fill) = (palette.alias_border_l3.into(), palette.alias_label_tertiary.into());
    let ring = super::motion::sprung(stat_item(hero, "ring"), percent, 0.4, move |percent| {
        context_ring(percent, track, fill)
    });
    let detail = claude.filter(|_| open).map(|context| context.detail(sizes, hero, cx));
    render_context_meter_with(&state, detail, ring, locale.as_tag(), &dispatch, viewport, cx)
}

fn stat_key(stat: ComposerStat) -> &'static str {
    match stat {
        ComposerStat::Activity => "composer-stat-activity",
        ComposerStat::Usage => "composer-stat-usage",
        ComposerStat::Context | ComposerStat::ContextSizes => CONTEXT_METER,
    }
}

fn pill(
    glyph: Option<&'static str>,
    label: String,
    dialog: Option<(
        ComposerStat,
        SharedString,
        String,
        Vec<(SharedString, String)>,
    )>,
    open: Option<ComposerStat>,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let hover = p.alias_interactive_bg_hover;
    let name = format!("stat-{}", glyph.unwrap_or("text"));
    let key = dialog.as_ref().map(|(stat, ..)| stat_key(*stat));
    let active = dialog
        .as_ref()
        .is_some_and(|(stat, ..)| open == Some(*stat))
        || key.is_some_and(super::steps::hot);
    let ink = if active {
        p.alias_label_secondary
    } else {
        p.alias_label_tertiary
    };
    let pill = div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(px(6.0))
        .h(px(22.0))
        .px(px(8.0))
        .rounded(px(radius::SM))
        .max_w_full()
        .text_size(px(12.0))
        .line_height(px(20.0))
        .text_color(ink)
        .whitespace_nowrap()
        .when_some(glyph, |pill, glyph| {
            pill.child(icon(glyph).size(14.0).color(ink))
        })
        .child(match label.split_once(" · ") {
            Some((first, second)) => div()
                .flex()
                .min_w_0()
                .child(truncated(morph(format!("{name}-first"), first.to_owned())))
                .child({
                    // The second figure gives way before the first does.
                    let mut rest = div().flex().min_w_0().overflow_hidden();
                    rest.style().flex_shrink = Some(1000.0);
                    rest.child(div().flex_none().mx(px(6.0)).child("·"))
                        .child(truncated(morph(format!("{name}-second"), second.to_owned())))
                }),
            None => truncated(morph(name.clone(), label)),
        });
    let Some((stat, title, value, rows)) = dialog else {
        return pill.into_any_element();
    };
    let owner = hero.clone();
    let opened = open == Some(stat);
    let trigger_bounds = std::rc::Rc::new(std::cell::Cell::new(None));
    let bounds = trigger_bounds.clone();
    let pill = pill
        .id(stat_key(stat))
        .on_hover(super::steps::track_hover(stat_key(stat)))
        .focusable()
        .tab_index(0)
        .relative()
        .child(
            gpui::canvas(
                |_, _, _| (),
                move |rect, (), _, _| {
                    bounds.set(Some(rect));
                    crate::diagnostics::composer_stat_bounds(stat as usize, rect);
                },
            )
            .absolute()
            .inset_0(),
        )
        .cursor_pointer()
        .hit_slop(px(0.0), dsh_ui_prelude::touch::slop(22.0))
        .hover(move |style| style.bg(hover))
        .when(opened, |pill| pill.bg(hover))
        .on_click(move |_, window, cx| {
            let _ = owner.update(cx, |hero, cx| {
                hero.set_composer_stat((!opened).then_some(stat), window, cx)
            });
        });
    let owner = hero.clone();
    div()
        .relative()
        .min_w_0()
        .child(pill)
        .when(opened, |anchor| {
            anchor.child(
                div()
                    .absolute()
                    .bottom(gpui::relative(1.0))
                    .left_0()
                    .mb(px(8.0))
                    .child(
                        gpui::deferred(
                            gpui::anchored()
                                .anchor(gpui::Corner::BottomLeft)
                                .snap_to_window_with_margin(px(12.0))
                                .child(
                                    super::motion::menu("composer-stat", stat_dialog(glyph, title, value, rows, cx).on_mouse_down_out(
                                        move |_, window, cx| {
                                            if trigger_bounds.get().is_some_and(|bounds| {
                                                bounds.contains(&window.mouse_position())
                                            }) {
                                                return;
                                            }
                                            let _ = owner.update(cx, |hero, cx| {
                                                if hero.turn.composer_stat == Some(stat) {
                                                    hero.set_composer_stat(None, window, cx);
                                                }
                                            });
                                        },
                                    )),
                                ),
                        )
                        .with_priority(2),
                    ),
            )
        })
        .into_any_element()
}

fn stats(
    values: &ProjectionValues,
    compact: bool,
    open: Option<ComposerStat>,
    sizes: Sizes,
    viewport: PopoverViewport,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Stats {
    let locale = cx.global::<dsh_ui_prelude::locale::Catalog>().locale();
    let mut stats = Stats::default();
    let [activity, usage_item, context] = &mut stats.items;
    let (activity_dialog, usage_dialog) = (&mut stats.activity_dialog, &mut stats.usage_dialog);
    // The short figures open nothing, as in the original, but on a phone they
    // look like buttons.
    let details = !compact || dsh_ui_prelude::touch::is();
    // A phone is too narrow for the long ones.
    let compact = compact || dsh_ui_prelude::touch::is() && viewport.width < SHORT_FIGURES_BELOW;
    if let Some(stats) = &values.session_stats {
        let speed = (stats.decode_ms > 0).then(|| {
            let tps = stats.decode_tokens as f64 / (stats.decode_ms as f64 / 1000.0);
            cx.t_with(
                "chat",
                "message.tokensPerSecond",
                &[("tps", &format_tokens_per_second(tps))],
            )
        });
        if stats.steps > 0 && (details || speed.is_some()) {
            let counts = cx
                .t_with(
                    "chat",
                    "stats.counts",
                    &[
                        ("turns", &stats.turns.to_string()),
                        ("steps", &stats.steps.to_string()),
                    ],
                )
                .to_string();
            let mut rows = Vec::new();
            for (key, ms) in [
                (
                    "stats.dialog.llmTime",
                    (stats.llm_ms > 0).then_some(stats.llm_ms as f64),
                ),
                (
                    "stats.dialog.toolTime",
                    (stats.tool_ms > 0).then_some(stats.tool_ms as f64),
                ),
                (
                    "stats.dialog.ttft",
                    (stats.ttft_steps > 0).then(|| stats.ttft_ms as f64 / stats.ttft_steps as f64),
                ),
            ] {
                if let Some(ms) = ms {
                    rows.push((cx.t("chat", key), compact_duration(ms, cx)));
                }
            }
            let label = match &speed {
                Some(speed) if compact => speed.to_string(),
                Some(speed) => format!("{counts} · {speed}"),
                None => counts.clone(),
            };
            if let Some(speed) = speed {
                rows.push((cx.t("chat", "stats.dialog.speed"), speed.to_string()));
            }
            let dialog = (!rows.is_empty() && details).then(|| {
                (
                    ComposerStat::Activity,
                    cx.t("chat", "stats.dialog.title"),
                    counts,
                    rows,
                )
            });
            *activity_dialog = dialog.is_some();
            *activity = Some(pill(Some("gauge-outline"), label, dialog, open, hero, cx));
        }
    }
    if let Some(usage) = &values.token_usage {
        let billed = usage
            .uncached_input_tokens
            .saturating_add(usage.cache_read_tokens)
            .saturating_add(usage.cache_write_tokens);
        if billed > 0 || usage.output_tokens > 0 {
            let hit = format_cache_hit_percent(usage.cache_read_tokens, billed, 0);
            let cache_label = hit
                .as_ref()
                .map(|percent| cx.t_with("chat", "stats.cacheHit", &[("percent", percent)]));
            if details || cache_label.is_some() {
                let total = billed.saturating_add(usage.output_tokens);
                let total_label = cx.t_with(
                    "chat",
                    "message.turnUsage.count",
                    &[("count", &format_tokens(total, locale))],
                );
                let label = match cache_label {
                    Some(cache) if compact => cache.to_string(),
                    Some(cache) => format!("{total_label} · {cache}"),
                    None => total_label.to_string(),
                };
                let mut rows = Vec::new();
                if let Some(hit) = hit {
                    rows.push((
                        cx.t("chat", "message.turnUsage.cacheHit"),
                        format!("{hit}%"),
                    ));
                }
                for (key, count) in [
                    ("message.turnUsage.input", usage.uncached_input_tokens),
                    ("message.turnUsage.cacheRead", usage.cache_read_tokens),
                    ("message.turnUsage.cacheWrite", usage.cache_write_tokens),
                    ("message.turnUsage.output", usage.output_tokens),
                ] {
                    if key != "message.turnUsage.cacheWrite" || count != 0 {
                        rows.push((cx.t("chat", key), exact_count(count, cx)));
                    }
                }
                let dialog = (
                    ComposerStat::Usage,
                    cx.t("chat", "stats.dialog.usageTitle"),
                    exact_count(total, cx),
                    rows,
                );
                *usage_dialog = details;
                *usage_item = Some(pill(
                    Some("database-outline"),
                    label,
                    details.then_some(dialog),
                    open,
                    hero,
                    cx,
                ));
            }
        }
    }
    *context = {
        let shown = matches!(open, Some(ComposerStat::Context | ComposerStat::ContextSizes));
        context_meter(values, shown, sizes, viewport, hero, cx)
    };
    stats
}

/// The oracle `StatsPills` row: activity, usage, and context occupancy.
pub(super) fn stats_pills(
    values: &ProjectionValues,
    compact: bool,
    open: Option<ComposerStat>,
    sizes: Sizes,
    viewport: PopoverViewport,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    crate::diagnostics::clear_composer_stat_bounds();
    let now = stats(values, compact, open, sizes, viewport, hero, cx);
    let shown = now.items.each_ref().map(Option::is_some);
    let stat_count = shown[..2].iter().filter(|shown| **shown).count();
    crate::diagnostics::set_card_count("composerStats", stat_count);
    crate::diagnostics::set_card_count("composerContext", usize::from(shown[2]));
    crate::diagnostics::set_card_count(
        "composerStatDialogs",
        usize::from(now.activity_dialog) + usize::from(now.usage_dialog),
    );
    crate::diagnostics::set_card_count(
        "composerStatOpen",
        usize::from(
            open == Some(ComposerStat::Activity) && now.activity_dialog
                || open == Some(ComposerStat::Usage) && now.usage_dialog,
        ),
    );
    let last = LAST_STATS.with_borrow_mut(|all| {
        if !shown.contains(&true) && !all.contains_key(&hero.entity_id()) {
            return None;
        }
        let last = all.entry(hero.entity_id()).or_default();
        if shown[0] {
            last.session_stats = values.session_stats.clone();
        }
        if shown[1] {
            last.token_usage = values.token_usage.clone();
        }
        if shown[2] {
            last.context_pressure = values.context_pressure;
            last.context_breakdown = values.context_breakdown;
            last.claude_context = values.claude_context.clone();
        }
        Some(last.clone())
    });
    let mut place = super::plugin_bridge::row_place(
        "conversation.composer.dock",
        &serde_json::Value::Null,
        22.0,
        stat_gap(),
        true,
    );
    let Some(last) = last else {
        for name in STAT_ITEMS {
            super::motion::begin(stat_item(hero, name), 0.0, 0.3);
        }
        return place;
    };
    // A figure the chat does not have goes out with the value it had.
    let going = shown.contains(&false).then(|| stats(&last, compact, None, Sizes::Hidden, viewport, hero, cx));
    let going = going.unwrap_or_default().items;
    let items = now.items.into_iter().zip(going).zip(STAT_ITEMS).enumerate();
    let items = items.flat_map(|(at, ((now, going), name))| {
        let item = now.or(going).unwrap_or_else(|| div().into_any_element());
        let item = super::motion::row_item(stat_item(hero, name), shown[at], stat_gap(), at < 2, item);
        // Plugins' entries follow the figures; the context ring comes last.
        (at == 2).then(|| place.take()).flatten().into_iter().chain([item])
    });
    Some(
        div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(stat_gap()))
            .children(items)
            .into_any_element(),
    )
}

fn compact_duration(ms: f64, cx: &App) -> String {
    let seconds = ms / 1000.0;
    if seconds < 60.0 {
        let seconds = (seconds * 10.0).round() / 10.0;
        cx.t_with(
            "chat",
            "duration.compactSeconds",
            &[("seconds", &seconds.to_string())],
        )
    } else {
        let seconds = seconds.round() as u64;
        cx.t_with(
            "chat",
            "duration.compactMinutes",
            &[
                ("minutes", &(seconds / 60).to_string()),
                ("seconds", &(seconds % 60).to_string()),
            ],
        )
    }
    .to_string()
}

/// Oracle conversation header: session title crumb, preset label, panel
/// actions, and the Chat / Trajectory view tabs.
/// Whether the session panel (its header toggle and its docked or overlay
/// pane) is shown. rc.3's Web app composes `ui-session-panel`.
pub(super) const SESSION_PANEL_TOGGLE: bool = true;

pub(super) fn header(
    title_key: SharedString,
    title: SharedString,
    crumbs: Option<AnyElement>,
    island: Vec<dsh_client_ui_session_panel::units::u126b::activities::IslandPart>,
    narrow: bool,
    preset: SharedString,
    activity: Option<AnyElement>,
    right_open: bool,
    header_width: f32,
    trajectory: bool,
    plugin_view: Option<String>,
    line: &super::tab_change::Line,
    panel_open: bool,
    drawer: bool,
    leading: f32,
    hero: WeakEntity<Hero>,
    cx: &App,
) -> impl IntoElement {
    use super::header_menus::HeaderMenu;
    let title_menu = hero.clone();
    let menu_owner = hero.clone();
    let open_menu = move |menu: HeaderMenu| {
        let owner = menu_owner.clone();
        move |_: &gpui::ClickEvent, window: &mut gpui::Window, cx: &mut App| {
            let _ = owner.update(cx, |hero, cx| {
                hero.toggle_header_menu(menu.clone(), window, cx)
            });
        }
    };
    const VIEWS: &str = "conversation.view";
    let plugin_views: Vec<(String, String)> = super::plugin_bridge::catalog_of(&[VIEWS])
        .into_iter()
        .filter(|entry| entry.slot == VIEWS)
        .filter_map(|entry| {
            let id = entry.id?;
            Some((id.clone(), entry.label.unwrap_or(id)))
        })
        .collect();
    let view_owner = hero.clone();
    let tab_owner = hero.clone();
    let select_tab = move |to_trajectory: bool| {
        let owner = tab_owner.clone();
        move |_: &gpui::ClickEvent, window: &mut gpui::Window, cx: &mut App| {
            let _ = owner.update(cx, |hero, cx| {
                hero.plugin_view = None;
                if to_trajectory {
                    hero.open_trajectory(window, cx);
                } else {
                    hero.close_trajectory();
                }
                cx.notify();
            });
        }
    };
    match &plugin_view {
        _ if trajectory => line.select("view-trajectory"),
        Some(id) => line.select(&format!("view-plugin-{id}")),
        None => line.select("view-chat"),
    }
    // Title row = header minus its 20px/12px insets. In the drawer the row is
    // too narrow for the preset chip no matter what the width math says.
    let start = dsh_ui_prelude::touch::pick(20.0, 16.0);
    let show_preset = !drawer && header_width - 32.0 - (leading - start).max(0.0) > PRESET_LABEL_MIN_ROW;
    let p = cx.theme().palette;
    let tertiary = p.alias_label_tertiary;
    let secondary = p.alias_label_secondary;
    let hover = p.alias_interactive_bg_hover;
    let menu_trigger_bounds = |index| {
        gpui::canvas(
            |_, _, _| (),
            move |bounds, (), _, _| {
                crate::diagnostics::set_header_menu_trigger_bounds(index, bounds);
            },
        )
        .absolute()
        .inset_0()
    };
    let lit = p.alias_interactive_bg_active;
    let header_button = |id: &'static str, glyph: &'static str, size: f32, open: bool| {
        div()
            .id(id)
            .debug_selector(move || id.into())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(crate::platform::touch_size(28.0)))
            .rounded(px(8.0))
            .cursor_pointer()
            .when(open, |button| button.bg(lit))
            .hover(move |style| style.bg(if open { lit } else { hover }))
            .child(icon(glyph).size(size).color(if open {
                p.alias_label_primary
            } else {
                secondary
            }))
    };
    let tab = |id: &'static str, label: SharedString, active: bool| {
        div()
            .id(id)
            .cursor_pointer()
            .relative()
            .flex()
            .items_center()
            .h(px(conv::TAB_HIT_BOX - 9.0))
            // Oracle: label ink 3px higher, underline on the header divider.
            .mb(px(-1.0))
            .pb(px(8.0))
            .px(px(10.0))
            .text_size(px(13.0))
            .line_height(px(16.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(line.color(id, active, p.alias_state_business_primary, tertiary))
            .child(label)
            .when(active, |tab| {
                tab.child(
                    div()
                        .absolute()
                        .bottom(px(0.0))
                        .left(px(10.0))
                        .right(px(10.0))
                        .h(px(conv::TAB_INDICATOR))
                        .child(line.under(p.alias_state_business_primary)),
                )
            })
    };
    // Room at the row's left for the window's buttons, `leading` from the
    // column's edge, or for the drawer's opener where the window has none.
    let own_new_session = drawer && !super::shell::leads();
    let opener_inset = if own_new_session { 22.0 } else { (leading - start).max(0.0) };
    // Long titles truncate. The cap shrinks with the row so narrow windows
    // still ellipsize instead of overflowing into the header buttons.
    let title_max = (header_width - 32.0 - opener_inset - dsh_ui_prelude::touch::pick(150.0, 104.0) - if own_new_session { 38.0 } else { 0.0 })
        .max(64.0)
        .min(236.0);
    // In the drawer a new-session button sits between the sidebar opener and
    // the title, since the rail's own button is gone with the sidebar.
    let drawer_new_session = own_new_session.then(|| {
        let owner = hero.clone();
        div()
            .id("header-new-session")
            .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 6.0)), dsh_ui_prelude::touch::slop(28.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(28.0))
            .rounded(px(8.0))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(move |_: &ClickEvent, window, cx| {
                let _ = owner.update(cx, |hero, cx| hero.open_session(None, window, cx));
            })
            .child(
                hint(
                    "header-new-session-hint",
                    cx.t(ns::SIDEBAR, "session.new.label"),
                    Side::Bottom,
                )
                .keys(super::shortcuts_web::keys("session.new"))
                .delay(500),
            )
            .child(icon("new-chat-outline").size(16.0).color(secondary))
            .into_any_element()
    });
    div()
        .flex()
        .flex_col()
        .flex_none()
        .h(px(HEADER_HEIGHT))
        .pt(px(11.0))
        .pl(px(start))
        .pr(px(dsh_ui_prelude::touch::pick(12.0, 6.0)))
        .border_b_1()
        .border_color(p.alias_border_l3)
        .child(
            div()
                .flex()
                .items_center()
                .h(px(28.0))
                .gap(px(dsh_ui_prelude::touch::pick(10.0, 2.0)))
                .when(opener_inset > 0.0, |row| row.pl(px(opener_inset)))
                .when_some(drawer_new_session, |row, button| row.child(button))
                .child(crumbs.unwrap_or_else(|| {
                    truncated(morph(title_key, title))
                        .debug_selector(|| "conversation-title".into())
                        .on_mouse_down(gpui::MouseButton::Right, move |event, window, cx| {
                            cx.stop_propagation();
                            let position = event.position + gpui::point(px(0.0), px(4.0));
                            let _ = title_menu.update(cx, |hero, cx| {
                                let Some(session) = hero.turn.session.clone() else {
                                    return;
                                };
                                hero.open_row_menu(
                                    HeaderMenu::Session(session.into(), position),
                                    window,
                                );
                                cx.notify();
                            });
                        })
                        .text_ellipsis()
                        .max_w(px(title_max))
                        // The drawer's tighter cluster keeps the title close
                        // to the new-session button instead of a padded gap.
                        .px(px(if drawer { 2.0 } else { 8.0 }))
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.alias_label_primary)
                        .into_any_element()
                }))
                .when(show_preset, |row| {
                    // The original lays the label 2px after the title's 10px gap.
                    row.child(
                        div()
                            .flex()
                            .items_center()
                            .ml(px(2.0))
                            .gap(px(4.0))
                            .text_size(px(12.0))
                            .line_height(px(22.0))
                            .text_color(tertiary)
                            .child(icon("agent-preset-outline").size(14.0).color(tertiary))
                            .child(preset),
                    )
                })
                // The activity pills follow the preset chip.
                .when_some(activity, |row, pills| row.child(pills))
                .children(super::plugin_bridge::row_place(
                    "conversation.session.header.actions",
                    &serde_json::Value::Null,
                    28.0,
                    10.0,
                    true,
                ))
                // Empty header space moves the window and zooms it on a double click.
                .child(div().flex_1().h_full().window_control_area(gpui::WindowControlArea::Drag))
                .when(SESSION_PANEL_TOGGLE, |row| row.child(
                    super::session_island::session_panel_toggle(&island, panel_open, narrow, cx)
                        .child(
                            hint(
                                "session-panel-hint",
                                cx.t(
                                    "sessionPanel",
                                    if panel_open {
                                        "toggle.hide"
                                    } else {
                                        "toggle.show"
                                    },
                                ),
                                Side::Bottom,
                            )
                            .delay(500),
                        )
                        .child(
                            gpui::canvas(
                                |_, _, _| (),
                                |bounds, (), _, _| {
                                    crate::diagnostics::set_session_panel_toggle_bounds(bounds);
                                },
                            )
                            .absolute()
                            .inset_0(),
                        )
                        .on_click(open_menu(HeaderMenu::Panel)),
                ))
                // Buttons of plugins follow the window's own, as in the original.
                .when(super::plugin_bridge::has_slot("conversation.session.header.utilities"), |row| {
                    let width = super::plugin_bridge::measure("header-utilities").map_or(28.0, |(w, _)| w.max(1.0));
                    row.child(div().flex_none().w(px(width)).h(px(28.0)).child(super::plugin_bridge::surface(
                        "header-utilities".to_owned(),
                        serde_json::json!({ "kind": "slot", "slot": "conversation.session.header.utilities" }).to_string(),
                    )))
                })
                .child(
                    header_button("conversation-more", "ellipsis-outline", 15.0, false)
                        .ml(px(-2.0))
                        .child(
                            hint(
                                "conversation-more-hint",
                                cx.t("conversation", "header.more"),
                                Side::Bottom,
                            )
                            .align_end(),
                        )
                        .child(menu_trigger_bounds(0))
                        .on_click(open_menu(HeaderMenu::More)),
                )
                // The oracle unmounts this expand control while the right
                // sidebar is open; the sidebar's own Collapse button replaces it.
                .when(!right_open, |row| {
                    row.child(
                        header_button("toggle-right-sidebar", "panel-right-outline", 15.0, false)
                            .ml(px(-2.0))
                            .child(
                                hint(
                                    "toggle-right-sidebar-hint",
                                    cx.t("sidebarRight", "chrome.expand"),
                                    Side::Bottom,
                                )
                                .keys(super::shortcuts_web::keys("sidebar.right.toggle"))
                                .delay(500),
                            )
                            .on_click(move |_, window, cx| {
                                let _ = hero.update(cx, |hero, cx| hero.toggle_right(window, cx));
                            }),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .items_end()
                .flex_1()
                // Oracle `.tabs` drops its 8px left padding below 768px.
                .ml(px(if drawer { -10.0 } else { -2.0 }))
                .gap(px(dsh_ui_prelude::touch::gap(12.0)))
                .child(
                    tab("view-chat", cx.t("chat", "view.chat"), !trajectory && plugin_view.is_none())
                        .on_click(select_tab(false)),
                )
                .child(
                    tab(
                        "view-trajectory",
                        cx.t("trajectory", "view.trajectory"),
                        trajectory,
                    )
                    .on_click(select_tab(true)),
                )
                .children(plugin_views.into_iter().map(|(id, label)| {
                    let owner = view_owner.clone();
                    let active = !trajectory && plugin_view.as_deref() == Some(id.as_str());
                    let target = id.clone();
                    tab(super::plugin_bridge::intern(&format!("view-plugin-{id}")), label.into(), active)
                        .on_click(move |_, _, cx| {
                            let target = target.clone();
                            let _ = owner.update(cx, |hero, cx| {
                                hero.close_trajectory();
                                hero.plugin_view = Some(target);
                                cx.notify();
                            });
                        })
                }))
                .child(
                    div()
                        .id("more-views")
                        .hit_slop(dsh_ui_prelude::touch::slop(22.0), dsh_ui_prelude::touch::slop(22.0))
                        .relative()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(22.0))
                        .ml(px(-2.0))
                        .mb(px(6.0))
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .hover(move |style| style.bg(hover))
                        .on_click(open_menu(HeaderMenu::Views))
                        .child(menu_trigger_bounds(1))
                        .child(icon("ellipsis-outline").size(13.0).color(secondary))
                        .child(hint(
                            "more-views-hint",
                            cx.t("conversation", "session.moreViews"),
                            Side::Right,
                        )),
                ),
        )
}

/// Mirror of `ui-workspace` `relative_time` buckets for compact row times.
pub(super) fn relative_time(at_ms: i64, cx: &App) -> SharedString {
    const MINUTE: i64 = 60_000;
    const HOUR: i64 = 3_600_000;
    const DAY: i64 = 86_400_000;
    let diff = (now_ms() - at_ms).max(0);
    let (key, n) = if diff < MINUTE {
        return cx.t("workspace", "time.now");
    } else if diff < HOUR {
        ("time.minutes", diff / MINUTE)
    } else if diff < DAY {
        ("time.hours", diff / HOUR)
    } else if diff < 30 * DAY {
        ("time.days", diff / DAY)
    } else if diff < 365 * DAY {
        ("time.months", diff / (30 * DAY))
    } else {
        ("time.years", diff / (365 * DAY))
    };
    cx.t_with("workspace", key, &[("n", &n.to_string())])
}

/// Oracle `PermissionSelect` container query: the mode label collapses once
/// the composer row is at most this wide.
pub(super) const PERMISSION_LABEL_MIN_ROW: f32 = 460.0;
/// Oracle `AgentPresetLabel` container query on the header title row.
pub(super) const PRESET_LABEL_MIN_ROW: f32 = 540.0;
/// The narrowest chat whose title row names the one activity on the Session
/// panel's button; below it the button shows the count alone.
pub(super) const PANEL_LABEL_MIN_COLUMN: f32 = 560.0;

/// Press-guard id of the turn usage dialog.
const TURN_USAGE: &str = "turn-usage";
/// Suffix of the expansion key that opens a turn's usage dialog.
pub(super) const USAGE_KEY_SUFFIX: &str = ":usage";

/// Localized summary text of a lifecycle notice row.
/// `cardDescription`: drops one trailing parenthetical from a declared description.
fn strip_trailing_parenthetical(text: &str) -> &str {
    let trimmed = text.trim_end();
    for (open, close) in [('(', ')'), ('（', '）')] {
        if let Some(inner) = trimmed.strip_suffix(close)
            && let Some(at) = inner.rfind(open)
            && !inner[at..].contains([')', '）'])
        {
            return inner[..at].trim();
        }
    }
    trimmed.trim()
}

pub(super) fn notice_summary(notice: &activity::Notice, cx: &App) -> SharedString {
    use activity::Notice;
    match notice {
        Notice::CompactionRunning => cx.t("chat", "message.compaction.running"),
        Notice::Compacted {
            items: Some(items),
            tokens,
        } => cx.t_with(
            "chat",
            "message.compaction.completed",
            &[
                ("items", &items.to_string()),
                ("tokens", &tokens.to_string()),
            ],
        ),
        Notice::Compacted { items: None, .. } => cx.t("chat", "message.compaction.landed"),
        Notice::CompactionFailed(text) if text.is_empty() => {
            cx.t("chat", "message.compaction.readFailed")
        }
        Notice::CompactionFailed(text) => text.clone().into(),
        Notice::Retry { message, .. } => message.clone().into(),
    }
}

/// Exact count with the locale grouping separator, as `formatExactTokens`.
fn exact_count(value: u64, cx: &App) -> String {
    let digits = value.to_string();
    let separator = cx.t("chat", "number.groupSeparator");
    let mut out = String::new();
    for (ix, digit) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix) % 3 == 0 {
            out.push_str(&separator);
        }
        out.push(digit);
    }
    cx.t_with("chat", "message.turnUsage.count", &[("count", &out)])
        .to_string()
}

/// Turn-usage details dialog (`TurnUsagePanel` over `stat-dialog.module.css`).
fn usage_panel(usage: &TurnUsage, key: String, hero: WeakEntity<Hero>, cx: &App) -> AnyElement {
    let mut rows: Vec<(SharedString, String)> = Vec::new();
    if let Some(routes) = &usage.routes {
        let routes = routes
            .iter()
            .map(|route| format!("{}/{}", route.provider, route.model))
            .collect::<Vec<_>>()
            .join(", ");
        rows.push((cx.t("chat", "message.turnUsage.model"), routes));
    }
    if let Some(read) = usage.cache_read_tokens
        && let Some(percent) =
            format_cache_hit_percent(read, usage.total_tokens - usage.output_tokens, 1)
    {
        rows.push((
            cx.t("chat", "message.turnUsage.cacheHit"),
            format!("{percent}%"),
        ));
    }
    rows.push((
        cx.t("chat", "message.turnUsage.input"),
        exact_count(usage.uncached_input_tokens, cx),
    ));
    if let Some(read) = usage.cache_read_tokens {
        rows.push((
            cx.t("chat", "message.turnUsage.cacheRead"),
            exact_count(read, cx),
        ));
    }
    if let Some(write) = usage.cache_write_tokens {
        rows.push((
            cx.t("chat", "message.turnUsage.cacheWrite"),
            exact_count(write, cx),
        ));
    }
    let mut output = exact_count(usage.output_tokens, cx);
    if let Some(reasoning) = usage.reasoning_tokens {
        output.push_str("  ");
        output.push_str(&cx.t_with(
            "chat",
            "message.turnUsage.reasoning",
            &[("tokens", &exact_count(reasoning, cx))],
        ));
    }
    rows.push((cx.t("chat", "message.turnUsage.output"), output));
    stat_dialog(
        Some("database-outline"),
        cx.t("chat", "message.turnUsage.title"),
        exact_count(usage.total_tokens, cx),
        rows,
        cx,
    )
    .on_mouse_down_out(move |event, _, cx| {
        super::press::dismissed(TURN_USAGE, event.position);
        let key = key.clone();
        let _ = hero.update(cx, |hero, cx| hero.toggle_turn(key, cx));
    })
    .into_any_element()
}

fn stat_dialog(
    glyph: Option<&'static str>,
    title: SharedString,
    value: String,
    rows: Vec<(SharedString, String)>,
    cx: &App,
) -> gpui::Div {
    let p = cx.theme().palette;
    super::menu::card(cx)
        .min_w(px(300.0))
        .max_w(px(440.0))
        .p(px(16.0))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(p.alias_label_secondary)
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .justify_between()
                .gap(px(16.0))
                .mb(px(8.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_primary)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .when_some(glyph, |title, glyph| {
                            title.child(icon(glyph).size(14.0).color(p.alias_label_primary))
                        })
                        .child(title),
                )
                .child(value),
        )
        .child(div().h(px(0.5)).mb(px(10.0)).bg(p.alias_border_l2))
        .child({
            let (names, values): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
            div()
                .flex()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .min_w(px(76.0))
                        .gap(px(6.0))
                        .text_color(p.alias_label_tertiary)
                        .whitespace_nowrap()
                        .children(names),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(6.0))
                        .text_right()
                        .text_color(p.alias_label_secondary)
                        .whitespace_nowrap()
                        .children(values),
                )
        })
}

/// `failureMessage`: sign-in and quota codes read as their own copy. That copy is
/// about API keys; a ChatGPT subscription says itself what is wrong and for how long.
fn failure_text(code: Option<&str>, message: &str, cx: &App) -> SharedString {
    match code {
        Some("QUOTA" | "AUTH") if message.contains("ChatGPT") => message.to_owned().into(),
        Some("ACCOUNT_SIGNED_OUT") => cx.t("chat", "message.failure.accountSignedOut"),
        Some("INTERRUPTED") => cx.t("chat", "message.failure.interrupted"),
        Some("ACCOUNT_SIGN_IN_REQUIRED") => cx.t("chat", "message.failure.accountSignInRequired"),
        Some("QUOTA" | "ACCOUNT_QUOTA") => cx.t("chat", "message.failure.quota"),
        Some("AUTH") => cx.t("chat", "message.failure.auth"),
        _ => message.to_owned().into(),
    }
}

fn whale_channel(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

struct WhaleFrames {
    image: Arc<gpui::RenderImage>,
    ends: Vec<Duration>,
}

fn load_whale_frames(color: [u8; 4]) -> image::ImageResult<WhaleFrames> {
    let (_, bytes) = dsh_ui_prelude::assets::STATIC_ASSETS
        .iter()
        .find(|(key, _)| *key == dsh_client_ui_core::theme::assets::STATIC_ASSET_RUNNING_WHALE_2X)
        .expect("the running whale is embedded in DshAssets");
    let decoder = image::codecs::png::PngDecoder::new(Cursor::new(*bytes))?.apng()?;
    let mut elapsed = Duration::ZERO;
    let mut ends = Vec::new();
    let mut frames = Vec::new();
    for frame in decoder.into_frames() {
        let mut frame = frame?;
        elapsed += Duration::from(frame.delay());
        ends.push(elapsed);
        let [r, g, b, alpha] = color;
        for pixel in frame.buffer_mut().chunks_exact_mut(4) {
            pixel.copy_from_slice(&[
                b,
                g,
                r,
                ((u16::from(pixel[3]) * u16::from(alpha) + 127) / 255) as u8,
            ]);
        }
        frames.push(frame);
    }
    Ok(WhaleFrames {
        image: Arc::new(gpui::RenderImage::new(frames)),
        ends,
    })
}

fn whale_tail(color: gpui::Rgba, font_size: f32, key: &str) -> AnyElement {
    let size = px(font_size);
    let forced_colors = crate::platform::forced_colors();
    if !super::motion::reduced() && !forced_colors {
        thread_local! {
            static WHALE: RefCell<HashMap<[u8; 4], Option<Rc<WhaleFrames>>>> = RefCell::default();
        }
        let channels = [color.r, color.g, color.b, color.a].map(whale_channel);
        let frames = WHALE.with_borrow_mut(|cache| {
            cache
                .entry(channels)
                .or_insert_with(|| load_whale_frames(channels).map(Rc::new).ok())
                .clone()
        });
        if let Some(frames) = frames
            && let Some(&duration) = frames.ends.last()
        {
            let cycle = duration;
            let shown = move |frames: &WhaleFrames, at: f32| {
                frames
                    .ends
                    .partition_point(|end| *end <= cycle.mul_f32(at))
                    .min(frames.ends.len() - 1)
            };
            let timing = frames.clone();
            return gpui::live(SharedString::from(format!("{key}-whale")), cycle, move |at| {
                let frame = shown(&frames, at);
                let image = frames.image.clone();
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let corners = gpui::Corners::default();
                        if window.paint_image(bounds, corners, image, frame, false).is_ok() {
                            crate::diagnostics::set_running_whale_frame(frame);
                        }
                    },
                )
                .flex_none()
                .size(size)
            })
            .changing_at(move |at| {
                timing.ends[shown(&timing, at)].as_secs_f32() / cycle.as_secs_f32()
            })
            .into_any_element();
        }
    }
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\" viewBox=\"0 0 16 16\" fill=\"none\"><path d=\"M8.844 13.742C8.967 12.328 8.45 10.4 8.45 9.65C8.45 8.94 8.88 8.43 9.6 8.43C11.285 8.43 12.106 8.281 12.685 8.104C13.71 7.791 14.585 6.768 15.055 5.945C15.137 5.803 14.99 5.641 14.829 5.671C13.829 5.86 12.828 5.376 11.827 4.978C10.659 4.514 9.491 4.707 8.935 4.876C8.805 4.915 8.658 4.819 8.636 4.686C8.468 3.643 7.405 2.615 5.498 2.238C4.54 2.048 3.748 1.574 3.347 1.202C3.252 1.113 3.088 1.125 3.03 1.242C2.628 2.059 2.168 3.82 5.248 6.115C5.82 6.494 6.31 6.785 6.574 7.637C6.72 8.104 6.157 9.168 6.061 9.368C5.157 11.27 5.089 12.19 4.926 13.742\" stroke=\"#{:02x}{:02x}{:02x}\" stroke-width=\"1\"/></svg>",
        whale_channel(color.r),
        whale_channel(color.g),
        whale_channel(color.b)
    );
    let image = std::sync::Arc::new(gpui::Image::from_bytes(
        gpui::ImageFormat::Svg,
        svg.into_bytes(),
    ));
    gpui::img(image).flex_none().size(size).into_any_element()
}

#[cfg(test)]
#[path = "chat/fork_tests.rs"]
mod fork_tests;

#[cfg(test)]
#[path = "chat/long_run_tests.rs"]
mod long_run_tests;

#[cfg(test)]
#[test]
fn running_whale_uses_embedded_alpha_and_frame_timing() {
    let frames = load_whale_frames([33, 79, 142, 255]).unwrap();
    assert_eq!(frames.image.frame_count(), 60);
    assert!(
        frames
            .ends
            .iter()
            .enumerate()
            .all(|(index, &end)| end.as_millis() == 50 * (index as u128 + 1))
    );
    let first = frames.image.as_bytes(0).unwrap();
    assert!(
        first
            .chunks_exact(4)
            .all(|pixel| pixel[..3] == [142, 79, 33])
    );
    assert!(
        first
            .chunks_exact(4)
            .any(|pixel| (1..255).contains(&pixel[3]))
    );
    assert_ne!(first, frames.image.as_bytes(20).unwrap());
}

/// A semibold title followed by a message in one wrapping text flow, so wrapped
/// lines return to the title's left edge like the oracle's inline spans.
/// `label` in its own colour with `text` wrapping after it.
fn labelled(label: &str, label_color: gpui::Hsla, text: &str) -> gpui::StyledText {
    gpui::StyledText::new(format!("{label}{text}")).with_highlights([(
        0..label.len(),
        gpui::HighlightStyle {
            color: Some(label_color),
            ..Default::default()
        },
    )])
}

fn inline_title_message(
    title: &str,
    title_color: gpui::Hsla,
    message: &str,
    message_color: gpui::Hsla,
) -> gpui::StyledText {
    // An en space stands in for the oracle's 6px title margin.
    let text = format!("{title}\u{2002}{message}");
    let split = title.len();
    gpui::StyledText::new(text).unselectable_prefix(split + '\u{2002}'.len_utf8()).with_highlights([
        (
            0..split,
            gpui::HighlightStyle {
                color: Some(title_color),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..Default::default()
            },
        ),
        (
            split..split + '\u{2002}'.len_utf8() + message.len(),
            gpui::HighlightStyle {
                color: Some(message_color),
                ..Default::default()
            },
        ),
    ])
}

const SWEEP_CYCLE: Duration = Duration::from_millis(1500);
const SWEEP_DELAY: Duration = Duration::from_millis(300);
/// The part of the cycle in which the light passes over the text.
const SWEEP_END: f32 = 0.666_667;

/// Where the light is at this part of the cycle, in widths of the text.
fn sweep(at: f32) -> Option<f32> {
    let passed = at / SWEEP_END;
    (passed > 0.0 && passed < 1.0).then_some(-1.0 + 2.0 * passed)
}

/// The light of [`shimmer_text`] for a title that changes by words.
pub(super) fn shimmer_light(tint: gpui::Hsla) -> dsh_ui_prelude::morph::Light {
    dsh_ui_prelude::morph::Light {
        tint,
        place: |shown| {
            let passed = shown.checked_sub(SWEEP_DELAY)?.as_nanos() % SWEEP_CYCLE.as_nanos();
            sweep(passed as f32 / SWEEP_CYCLE.as_nanos() as f32)
        },
    }
}

pub(super) fn shimmer_text(
    text: SharedString,
    tint: gpui::Hsla,
    id: SharedString,
    report_phase: bool,
) -> gpui::AnyElement {
    if super::motion::reduced() {
        return div().child(text).into_any_element();
    }
    /// The steps [`crate::diagnostics`] tells apart.
    const STEPS: f32 = 48.0;
    gpui::live(id, SWEEP_CYCLE, move |at| {
        if report_phase {
            crate::diagnostics::set_running_shimmer_step(((at / SWEEP_END).min(1.0) * STEPS) as u8);
        }
        let text = gpui::StyledText::new(text.clone());
        match sweep(at) {
            Some(offset) => text.with_glyph_highlight(tint, offset),
            None => text,
        }
    })
    .with_delay(SWEEP_DELAY)
    // It passes in every step and rests until the next cycle.
    .changing_at(|at| if at < SWEEP_END { at } else { 1.0 })
    .into_any_element()
}

#[cfg(test)]
#[test]
fn sub_calls_show_only_under_an_open_program() {
    use super::tool_call::ToolCall;
    let step = |id: &str, name: &str, parent: Option<&str>| {
        let mut step = Step::new(StepKind::of_tool(name));
        step.call = Some(ToolCall::started(id, name, "{}", parent, None));
        step.parent = parent.map(str::to_owned);
        step
    };
    let program = step("p", "run_code", None);
    let reads: Vec<Step> = (0..26)
        .map(|ix| step(&format!("r{ix}"), "read", Some("p")))
        .collect();
    let sub_calls = HashMap::from([("p".to_owned(), vec!["read".to_owned(); 26])]);
    let lay_out = |expanded: &HashSet<String>| {
        let mut tree = HashMap::new();
        let mut placed = vec![place(&mut tree, &sub_calls, expanded, false, "k:p", &program)];
        placed.extend(
            reads
                .iter()
                .enumerate()
                .map(|(ix, read)| place(&mut tree, &sub_calls, expanded, false, &format!("k:{ix}"), read)),
        );
        placed
    };
    let closed = lay_out(&HashSet::new());
    assert!(matches!(closed[0], Place::Shown));
    assert!(closed[1..].iter().all(|place| matches!(place, Place::Hidden)));

    let open = lay_out(&HashSet::from(["k:p".to_owned()]));
    assert!(open[..21].iter().all(|place| matches!(place, Place::Shown)));
    assert!(matches!(
        &open[21],
        Place::Omitted { program, hidden: 6, total: 26 } if program == "k:p"
    ));
    assert!(open[22..].iter().all(|place| matches!(place, Place::Hidden)));
}

#[cfg(test)]
#[test]
fn a_finished_turn_draws_a_picture_once() {
    let mut step = Step::new(StepKind::of_tool("codex_image_generate"));
    let message = serde_json::json!({ "content": [{ "type": "image", "attachment": { "attachmentId": "elephant" } }] });
    step.generated = super::activity::generated_images("codex_image_generate", &message, &message, false);
    let member = || Member {
        key: "k".into(), step: step.clone(), expanded: false, depth: 0, seat: Seat::Row, guides: Vec::new(),
    };
    let mut lines = vec![
        ChatLine::Step { top: 0.0, member: member() },
        ChatLine::Summary {
            key: "g".into(),
            history_span: None,
            top: 0.0,
            kinds: Default::default(),
            live: None,
            expanded: true,
            members: vec![member()],
        },
    ];
    assert_eq!(take_pictures(&mut lines, std::slice::from_ref(&step)).len(), 1);
    for line in &lines {
        let members = match line {
            ChatLine::Step { member, .. } => std::slice::from_ref(member),
            ChatLine::Summary { members, .. } => members.as_slice(),
            _ => unreachable!(),
        };
        assert!(members.iter().all(|member| member.step.generated.is_empty()));
    }
}

/// The rows of a chat, one word each, after `events`.
#[cfg(test)]
fn rows_after(events: &[(&str, serde_json::Value)], echoes: &[&Echo]) -> Vec<String> {
    rows_while(false, events, echoes)
}

#[cfg(test)]
#[test]
fn a_clipped_turn_projects_steps_and_rejoins_its_start() {
    use dsh_client_ui_core::conversation::browser::{SessionWireEvent, TranscriptProjection};
    use serde_json::json;

    let event = |seq, kind, data| json!({"seq": seq, "time": 1_000 * seq, "type": kind,
        "data": data, "surfaceOp": "append"});
    let start = [
        event(1, "turn/start", json!({"turn": 7})),
        event(2, "user/message", json!({"turn": 7, "source": {"kind": "user"},
            "content": [{"type": "text", "text": "Read the fixture"}]})),
        event(3, "assistant/message", json!({"turn": 7, "message": {
            "content": [{"type": "reasoning", "text": "Earlier work"}]
        }})),
    ];
    for end in [None, Some("aborted"), Some("completed")] {
        let mut tail = vec![event(4, "assistant/message", json!({"turn": 7, "message": {
            "content": [{"type": "tool-call", "id": "read-1", "name": "read", "arguments": {"path": "fixture.txt"}}]
        }})), event(5, "tool/result", json!({"turn": 7, "message": {
            "source": {"callId": "read-1"}, "content": [{"type": "text", "text": "a result"}]
        }}))];
        if let Some(reason) = end {
            tail.push(event(6, "turn/end", json!({"turn": 7, "reason": {"kind": reason}})));
        }
        let wire = |events: &[serde_json::Value]| -> Vec<SessionWireEvent> {
            events.iter().map(|event| serde_json::from_value(event.clone()).unwrap()).collect()
        };
        let mut transcript = TranscriptProjection::default();
        transcript.replace_events(&wire(&tail));
        let mut activity = Activity::default();
        for event in &tail {
            activity.apply(event);
        }
        let derive = |transcript: &TranscriptProjection, activity: &Activity| derive_lines(
            &transcript.rows, &HashSet::new(), &HashMap::new(), activity, end.is_none(),
            &[], ChatPrefs::default(), None, &Default::default(), None, &[], ProjectionHead::read(transcript, activity), None,
        );
        let (lines, turns, _) = derive(&transcript, &activity);
        assert_eq!(activity.steps(7).len(), 1, "tail of {end:?} preserves the work step");
        assert!(!lines.is_empty(), "tail of {end:?} without an answer still has a transcript");
        assert_eq!(turns.iter().map(|turn| turn.turn).collect::<Vec<_>>(), [7]);

        transcript.prepend_events(&wire(&start[2..]));
        activity.clear();
        for event in start[2..].iter().chain(&tail) {
            activity.apply(event);
        }
        let (_, turns, _) = derive(&transcript, &activity);
        assert_eq!(activity.steps(7).len(), 2);
        assert_eq!(turns.iter().map(|turn| turn.turn).collect::<Vec<_>>(), [7]);

        transcript.prepend_events(&wire(&start[..2]));
        activity.clear();
        for event in start.iter().chain(&tail) {
            activity.apply(event);
        }
        let (lines, turns, _) = derive(&transcript, &activity);
        assert_eq!(activity.steps(7).len(), 2);
        assert_eq!(turns.iter().map(|turn| turn.turn).collect::<Vec<_>>(), [7]);
        assert!(matches!(&lines[0], ChatLine::User { text, .. } if text.as_ref() == "Read the fixture"));
        assert_eq!(activity.duration(7), end.map(|_| 5_000));
    }
}

/// [`rows_after`] of a chat whose turn is `running`.
#[cfg(test)]
fn rows_while(running: bool, events: &[(&str, serde_json::Value)], echoes: &[&Echo]) -> Vec<String> {
    rows_offering(None, running, events, echoes)
}

/// [`rows_while`] of a chat whose model offered `cards`.
#[cfg(test)]
fn rows_offering(
    cards: Option<&super::action_cards::View>,
    running: bool,
    events: &[(&str, serde_json::Value)],
    echoes: &[&Echo],
) -> Vec<String> {
    use serde_json::json;

    let mut activity = Activity::default();
    let records: Vec<_> = (1..)
        .zip(events)
        .map(|(seq, (kind, data))| {
            let time = 1_000 * seq;
            let event = json!({"type": kind, "seq": seq, "time": time, "data": data, "surfaceOp": "append"});
            activity.apply(&event);
            json!({"type": "event", "seq": seq, "time": time, "event": event})
        })
        .collect();
    let frame = json!({"type": "snapshot", "cursor": records.len(), "hasMore": false,
        "records": records, "projections": {}});
    let mut transcript = dsh_client_ui_core::conversation::browser::TranscriptProjection::default();
    transcript.apply_frame(serde_json::from_value(frame).unwrap());
    let echoes: Vec<_> =
        echoes.iter().copied().filter(|echo| !activity.observed(&echo.request)).collect();
    let (lines, _, _) = derive_lines(
        &transcript.rows,
        &HashSet::new(),
        &HashMap::new(),
        &activity,
        running,
        &[],
        ChatPrefs::default(),
        None,
        &Default::default(),
        cards,
        &echoes,
        ProjectionHead::read(&transcript, &activity),
        None,
    );
    let word = |line: &ChatLine| match line {
        ChatLine::User { text, waiting: true, .. } => Some(format!("sending {text}")),
        ChatLine::User { text, .. } => Some(format!("asked {text}")),
        ChatLine::Trigger { .. } => Some("noticed".to_owned()),
        ChatLine::Assistant { .. } => Some("answered".to_owned()),
        ChatLine::ActionCard { card, .. } => Some(format!("offered {card}")),
        ChatLine::Presented { files, .. } => Some(format!("presented {}", files.len())),
        ChatLine::TurnError { message, .. } => Some(format!("failed {message}")),
        ChatLine::Error { text, .. } => Some(format!("error {text}")),
        ChatLine::Live { .. } => Some("running".to_owned()),
        _ => None,
    };
    lines.iter().filter_map(word).collect()
}

/// The report of a subagent opens a turn as a notice, never as a message of
/// the person, whether or not the turn got to read it.
#[cfg(test)]
#[test]
fn a_report_that_opens_a_turn_is_not_a_message_of_the_person() {
    use serde_json::json;

    let report = json!({"id": "r", "role": "user", "content": [{"type": "text", "text": "report"}],
        "source": {"kind": "subagent-settled", "form": "notice", "stopReason": "completed"}});
    let taken = [
        ("agent/inbox/spliced", json!({"target": "next-turn", "start": 0, "inserted": [report.clone()]})),
        ("turn/start", json!({"turn": 1})),
        ("agent/inbox/spliced", json!({"target": "next-turn", "start": 0, "removedCount": 1, "inserted": []})),
    ];
    let mut read = taken.to_vec();
    read.extend([
        ("step/start", json!({"turn": 1, "step": 1})),
        ("user/message", report),
        ("assistant/message", json!({"turn": 1, "step": 1, "message": {
            "source": {"provider": "p", "model": "m"}, "content": [{"type": "text", "text": "yes"}]}})),
        ("step/end", json!({"turn": 1, "step": 1})),
        ("turn/end", json!({"turn": 1, "reason": {"kind": "completed"}})),
    ]);
    assert_eq!(rows_after(&read, &[]), ["noticed", "answered"]);
    let mut unread = taken.to_vec();
    unread.push(("turn/end", json!({"turn": 1, "reason": {"kind": "aborted"}})));
    assert!(rows_after(&unread, &[]).is_empty());
}

/// `/plan <message>` puts its notice and the message into one batch.
#[cfg(test)]
#[test]
fn a_notice_beside_a_message_of_the_person_does_not_open_the_turn() {
    use serde_json::json;

    let message = |id: &str, kind: &str| {
        json!({"id": id, "role": "user", "content": [{"type": "text", "text": id}], "source": {"kind": kind}})
    };
    let rows = |batch: &[serde_json::Value]| {
        let mut events = vec![
            ("agent/inbox/spliced", json!({"target": "next-step", "start": 0, "inserted": batch})),
            ("turn/start", json!({"turn": 1})),
            ("agent/inbox/spliced",
                json!({"target": "next-step", "start": 0, "removedCount": batch.len(), "inserted": []})),
            ("step/start", json!({"turn": 1, "step": 1})),
        ];
        events.extend(batch.iter().map(|message| ("user/message", message.clone())));
        events.push(("step/end", json!({"turn": 1, "step": 1})));
        events.push(("turn/end", json!({"turn": 1, "reason": {"kind": "completed"}})));
        rows_after(&events, &[])
    };
    let notice = message("notice", "plan-mode");
    assert_eq!(rows(&[notice.clone(), message("plan it", "user")]), ["asked plan it"]);
    assert_eq!(rows(&[notice]), ["noticed"]);
}

/// An offered card comes below the answer of its turn once the turn ended.
#[cfg(test)]
#[test]
fn an_offered_card_comes_below_the_finished_answer() {
    use serde_json::json;

    let answer = |turn: u64, id: &str| {
        [
            ("turn/start", json!({"turn": turn})),
            ("step/start", json!({"turn": turn, "step": 1})),
            ("user/message", json!({"id": id, "role": "user", "content": [{"type": "text", "text": id}],
                "source": {"kind": "user", "rpcId": id}})),
            ("assistant/message", json!({"turn": turn, "step": 1, "message": {
                "source": {"provider": "p", "model": "m"}, "content": [{"type": "text", "text": "yes"}]}})),
            ("step/end", json!({"turn": turn, "step": 1})),
        ]
    };
    let end = |turn: u64| ("turn/end", json!({"turn": turn, "reason": {"kind": "completed"}}));
    let card = json!({"cardId": "c", "turn": 1, "action": "x", "title": "T", "brief": "B", "details": {}});
    let cards = serde_json::from_value(json!({"proposals": {"c": card}, "decisions": {}})).unwrap();

    let mut events = answer(1, "one").to_vec();
    assert_eq!(rows_offering(Some(&cards), true, &events, &[]), ["asked one", "answered", "running"]);
    events.push(end(1));
    assert_eq!(rows_offering(Some(&cards), false, &events, &[]), ["asked one", "answered", "offered c"]);
    events.extend(answer(2, "two"));
    events.push(end(2));
    let rows = ["asked one", "answered", "offered c", "asked two", "answered"];
    assert_eq!(rows_offering(Some(&cards), false, &events, &[]), rows);
}

/// A provider may report no usage; the files of the turn are listed all the same.
#[cfg(test)]
#[test]
fn the_files_of_a_turn_are_listed_without_usage_numbers() {
    use serde_json::json;

    let mut answer = json!({"turn": 1, "step": 1, "message": {
        "source": {"provider": "p", "model": "m"}, "content": [{"type": "text", "text": "yes"}]}});
    for usage in [None, Some(json!({"inputTokens": 1, "outputTokens": 1, "totalTokens": 2}))] {
        if let Some(usage) = usage {
            answer["usage"] = usage;
        }
        let events = [
            ("turn/start", json!({"turn": 1})),
            ("step/start", json!({"turn": 1, "step": 1})),
            ("deliverables/presented", json!({"turn": 1, "files": [{"path": "/w/a.md"}]})),
            ("assistant/message", answer.clone()),
            ("step/end", json!({"turn": 1, "step": 1})),
            ("turn/end", json!({"turn": 1, "reason": {"kind": "completed"}})),
        ];
        assert_eq!(rows_after(&events, &[]), ["answered", "presented 1"]);
    }
}

/// The running line stays below a message that is sent into its turn, and the
/// turn reading that message moves neither of them.
#[cfg(test)]
#[test]
fn a_message_sent_into_a_turn_keeps_its_place_when_the_turn_reads_it() {
    use serde_json::json;

    let message = |id: &str| {
        json!({"id": id, "role": "user", "content": [{"type": "text", "text": id}],
            "source": {"kind": "user", "rpcId": format!("request-{id}")}})
    };
    let echo = Echo {
        request: "request-two".to_owned(),
        text: "two".into(),
        attached: Rc::new([]),
        time: 0,
        queued: false,
        accepted: true,
    };
    let splice = |removed: u64, inserted: serde_json::Value| {
        ("agent/inbox/spliced", json!({"target": "next-step", "start": 0, "removedCount": removed, "inserted": inserted}))
    };
    let mut events = vec![
        ("agent/inbox/spliced", json!({"target": "next-turn", "start": 0, "inserted": [message("one")]})),
        ("turn/start", json!({"turn": 1})),
        ("agent/inbox/spliced", json!({"target": "next-turn", "start": 0, "removedCount": 1, "inserted": []})),
        ("step/start", json!({"turn": 1, "step": 1})),
        ("user/message", message("one")),
        ("assistant/message", json!({"turn": 1, "step": 1, "message": {
            "source": {"provider": "p", "model": "m"}, "content": [{"type": "text", "text": "yes"}]}})),
        ("step/end", json!({"turn": 1, "step": 1})),
    ];
    assert_eq!(rows_while(true, &events, &[]), ["asked one", "answered", "running"]);
    assert_eq!(rows_while(true, &events, &[&echo]), ["asked one", "answered", "sending two", "running"]);
    events.push(splice(0, json!([message("two")])));
    assert_eq!(rows_while(true, &events, &[&echo]), ["asked one", "answered", "sending two", "running"]);
    // The turn takes the message out of its inbox, starts a step and logs the message.
    for event in [splice(1, json!([])), ("step/start", json!({"turn": 1, "step": 2}))] {
        events.push(event);
        assert_eq!(rows_while(true, &events, &[]), ["asked one", "answered", "sending two", "running"]);
    }
    events.push(("user/message", message("two")));
    assert_eq!(rows_while(true, &events, &[&echo]), ["asked one", "answered", "asked two", "running"]);
    // One that is taken back leaves at once.
    events.push(splice(0, json!([message("three")])));
    assert_eq!(rows_while(true, &events, &[]), ["asked one", "answered", "asked two", "sending three", "running"]);
    events.push(("agent/inbox/spliced", json!({"target": "next-step", "start": 0, "removedCount": 1, "inserted": [],
        "outcome": "canceled"})));
    assert_eq!(rows_while(true, &events, &[]), ["asked one", "answered", "asked two", "running"]);
}

/// A plugin can fail a turn before the turn logs the message that opened it.
#[cfg(test)]
#[test]
fn a_message_its_turn_never_read_stays_in_that_turn() {
    use serde_json::json;

    let message = |id: &str| {
        json!({"id": id, "role": "user", "content": [{"type": "text", "text": id}],
            "source": {"kind": "user", "rpcId": format!("request-{id}")}})
    };
    let queued = |id: &str| {
        ("agent/inbox/spliced", json!({"target": "next-turn", "start": 0, "inserted": [message(id)]}))
    };
    let taken = || {
        ("agent/inbox/spliced", json!({"target": "next-turn", "start": 0, "removedCount": 1, "inserted": []}))
    };
    let start = |turn: u64| ("turn/start", json!({"turn": turn}));
    let answered = |turn: u64, id: &str| {
        [
            queued(id),
            start(turn),
            taken(),
            ("step/start", json!({"turn": turn, "step": 1})),
            ("user/message", message(id)),
            ("assistant/message", json!({"turn": turn, "step": 1, "message": {
                "source": {"provider": "p", "model": "m"}, "content": [{"type": "text", "text": "yes"}]}})),
            ("step/end", json!({"turn": turn, "step": 1})),
            ("turn/end", json!({"turn": turn, "reason": {"kind": "completed"}})),
        ]
    };
    let echo = |id: &str| Echo {
        request: format!("request-{id}"),
        text: id.to_owned().into(),
        attached: Rc::new([]),
        time: 0,
        queued: false,
        accepted: true,
    };
    let (two, three) = (echo("two"), echo("three"));

    let mut events = answered(1, "one").to_vec();
    events.extend([queued("two"), start(2), taken()]);
    assert_eq!(rows_after(&events, &[&two]), ["asked one", "answered", "sending two"]);
    events.push(("turn/end", json!({"turn": 2, "reason": {"kind": "error",
        "error": {"code": "JS_PRE_STEP_FAILED", "message": "gone"}}})));
    let failed = ["asked one", "answered", "asked two", "failed gone"];
    assert_eq!(rows_after(&events, &[&two]), failed);
    assert_eq!(rows_after(&events, &[]), failed, "opened again");
    assert_eq!(rows_after(&events, &[&two, &three])[4..], ["sending three"]);
    events.extend(answered(3, "three"));
    assert_eq!(rows_after(&events, &[&two, &three])[..4], failed);
    assert_eq!(rows_after(&events, &[&two, &three])[4..], ["asked three", "answered"]);

    // The first message of a chat, stopped before its turn read it.
    let mut events = vec![queued("one"), start(1), taken()];
    events.push(("turn/end", json!({"turn": 1, "reason": {"kind": "aborted"}})));
    assert_eq!(rows_after(&events, &[&echo("one")]), ["asked one"]);
}
