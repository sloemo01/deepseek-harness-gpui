//! Composer submission and transcript presentation over the Host Session API.

use dsh_client_ui_conversation::units::{u117c::workspace_title_of, u119c::InputBarVariant};
use dsh_client_ui_core::composer::InputPhase;
use dsh_client_ui_core::conversation::browser::{SessionFollowFrame, TranscriptProjection};
use dsh_ui_prelude::{ActiveTheme, Localize, metrics::composer as cm};
use gpui::{
    App, Context, IntoElement, ListAlignment, ListState, ParentElement, SharedString, Styled,
    Window, div, list, prelude::*, px,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

use serde::Deserialize;
use serde_json::{Value, json};

use super::activity::Activity;
use super::attachments::{self, Attachment, Upload};
use super::composer_files;
use super::image_limits::prompt_error_text;
use super::chat::{self, ChatLine, ComposerStat, ProjectionValues};
use super::{Hero, column_width};
use crate::transport::{self, Mux, UnaryFailure};

const FOLLOW: &str = "session/follow";
const MAX_PROMPT_BYTES: usize = 64 * 1024;
/// Oracle initial history: at least 50 append-origin user/assistant messages
/// across two Turn starts, hard-capped at 500 messages by the Host pager.
const HISTORY_MIN_MESSAGES: usize = 50;
const HISTORY_MIN_TURNS: usize = 2;
const HISTORY_MAX_MESSAGES: usize = 500;
/// Pixels laid out above and below the transcript viewport.
const TRANSCRIPT_OVERDRAW: f32 = 512.0;

fn initial_history_request(address: Value) -> Value {
    json!({
        "address": address,
        "maxMessages": HISTORY_MAX_MESSAGES,
        "turnWindow": {
            "minMessages": HISTORY_MIN_MESSAGES,
            "minTurns": HISTORY_MIN_TURNS,
        },
    })
}

fn initial_follow_request(address: Value) -> Value {
    let mut request = initial_history_request(address);
    if let Some(object) = request.as_object_mut() {
        object.insert("activate".into(), json!(true));
        object.insert("assistantStream".into(), json!(true));
        object.insert("compactDurableStreams".into(), json!(true));
    }
    request
}

#[cfg(test)]
mod history_window_tests {
    use super::{initial_follow_request, initial_history_request};
    use serde_json::json;

    #[test]
    fn initial_history_uses_the_oracle_turn_window_and_hard_cap() {
        let address = json!({"kind": "session", "sessionId": "session-1"});
        assert_eq!(
            initial_history_request(address.clone()),
            json!({
                "address": address,
                "maxMessages": 500,
                "turnWindow": {"minMessages": 50, "minTurns": 2},
            })
        );
    }

    #[test]
    fn initial_follow_pairs_the_oracle_window_with_live_stream_options() {
        let address = json!({"kind": "session", "sessionId": "session-1"});
        assert_eq!(
            initial_follow_request(address.clone()),
            json!({
                "address": address,
                "activate": true,
                "assistantStream": true,
                "compactDurableStreams": true,
                "maxMessages": 500,
                "turnWindow": {"minMessages": 50, "minTurns": 2},
            })
        );
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreatedSession {
    session_id: String,
}

#[derive(Deserialize)]
struct AcceptedPrompt {
    accepted: bool,
}

fn take_startup_submit(
    pending: &mut Option<(String, bool)>,
    destination_ready: bool,
) -> Option<(String, bool)> {
    if destination_ready { pending.take() } else { None }
}

fn session_create_destination<'a>(
    workspace: Option<&'a str>,
    preset: &'a str,
) -> Option<(&'a str, &'a str)> {
    workspace
        .filter(|id| !id.is_empty())
        .zip((!preset.is_empty()).then_some(preset))
}

#[cfg(test)]
mod startup_tests {
    use super::{Turn, session_create_destination, take_startup_submit};

    #[test]
    fn submit_waits_for_the_live_destination_and_keeps_the_later_draft() {
        let mut turn = Turn::new();
        turn.draft = "first prompt".to_owned();
        let mut pending = Some((turn.draft.clone(), false));
        for (workspace, preset) in [(None, "standard"), (Some("workspace"), "")] {
            let destination = session_create_destination(workspace, preset);
            assert_eq!(destination, None);
            assert_eq!(take_startup_submit(&mut pending, destination.is_some()), None);
        }

        turn.draft.push_str(" with a later edit");
        let destination = session_create_destination(Some("workspace"), "standard");
        let (submitted, steer) =
            take_startup_submit(&mut pending, destination.is_some()).unwrap();
        assert_eq!(submitted, "first prompt");
        assert!(!steer);
        turn.startup_submitted_draft = Some(submitted);
        turn.clear_submitted_draft();
        assert_eq!(turn.draft, "first prompt with a later edit");
        assert_eq!(take_startup_submit(&mut pending, true), None);
    }
}

pub(super) struct Turn {
    pub(super) draft: String,
    pub(super) attachments: Vec<Attachment>,
    pub(super) submitting_files: bool,
    pub(super) draft_revision: u64,
    submission_generation: u64,
    startup_submitted_draft: Option<String>,
    create_when_ready: bool,
    pub(super) session: Option<String>,
    pub(super) follow_generation: u64,
    carrier: Option<Mux>,
    pub(super) snapshot_ready: bool,
    /// Whether a `session/events` page was shown before the follow snapshot.
    history_preview: bool,
    creating: bool,
    pub(super) pending_plus_menu: bool,
    /// Provider, model and effort picked before the session exists.
    pending_model: Option<(String, String, Option<String>)>,
    /// Agent teamwork chosen before the Session exists.
    pub(super) pending_team: Option<bool>,
    /// `session/selectModel` calls in flight; a queued prompt waits for them.
    selecting_model: usize,
    queued: Option<String>,
    /// Request that opens the turn being started; it is never a queue row.
    pub(super) opening_request: Option<String>,
    /// Sent messages the Session log does not show yet.
    pub(super) echoes: Vec<chat::Echo>,
    /// Echo whose request the Host has not accepted.
    unaccepted: Option<String>,
    submission_phase: InputPhase,
    wait_for_end: bool,
    pub(super) transcript: TranscriptProjection,
    pub(super) lines: Rc<RefCell<Vec<ChatLine>>>,
    pub(super) list: ListState,
    pub(super) selection: gpui::TextSelection,
    pub(super) follow: super::follow::Follow,
    /// Turn keys whose "Completed in" disclosure is open.
    pub(super) expanded: HashSet<String>,
    pub(super) composer_stat: Option<ComposerStat>,
    /// Local thumbs state keyed by the reply row that ended the turn.
    feedback: HashMap<String, bool>,
    pub(super) projections: Rc<RefCell<ProjectionValues>>,
    projections_pending: bool,
    /// Whether the session's projections were read, with or without success.
    projections_read: bool,
    /// Files that wait for the Host's image limits.
    pub(super) unchecked_files: Vec<crate::platform::File>,
    projections_dirty: bool,
    pub(super) activity: Activity,
    ticking: bool,
    /// Shared row texts reused across re-derivations.
    texts: HashMap<String, SharedString>,
    pub(super) prefs: chat::ChatPrefs,
    /// The queued submission steers the running turn instead of queueing.
    steer: bool,
    /// Native-action state of presented-file cards.
    pub(super) presented: super::presented::PresentedUi,
    /// Compact serialized raw events of the loaded window, oldest first; an
    /// older history page deserializes them to refold the activity.
    pub(super) events: Vec<String>,
    /// The Host holds history before the loaded window.
    pub(super) has_more: bool,
    /// Loaded Turns and the line each one starts at.
    loaded_turns: Vec<super::turn_rail::LoadedTurn>,
    pub(super) rail: super::turn_rail::TurnRail,
    /// Generation of the running turn jump; a newer jump or session drops it.
    pub(super) jump_generation: u64,
}

impl Turn {
    pub(super) fn clear_submitted_draft(&mut self) {
        let startup_draft = self.startup_submitted_draft.take();
        if startup_draft.as_ref().is_none_or(|draft| draft == &self.draft) {
            self.draft.clear();
            self.draft_revision += 1;
        }
    }

    pub(super) fn command_of(&self, call_id: &str) -> Option<SharedString> {
        self.activity.command_of(call_id)
    }

    pub(super) fn new() -> Self {
        let list = ListState::new(0, ListAlignment::Top, px(TRANSCRIPT_OVERDRAW));
        crate::diagnostics::set_transcript_scroll(list.clone());
        Self {
            follow: super::follow::Follow::default(),
            selection: gpui::TextSelection::default(),
            draft: String::new(),
            attachments: Vec::new(),
            submitting_files: false,
            draft_revision: 0,
            submission_generation: 0,
            startup_submitted_draft: None,
            create_when_ready: false,
            session: None,
            follow_generation: 0,
            carrier: None,
            snapshot_ready: false,
            history_preview: false,
            creating: false,
            pending_plus_menu: false,
            pending_model: None,
            pending_team: None,
            selecting_model: 0,
            queued: None,
            opening_request: None,
            echoes: Vec::new(),
            unaccepted: None,
            submission_phase: InputPhase::Plain,
            wait_for_end: false,
            transcript: TranscriptProjection::default(),
            lines: Rc::default(),
            list,
            expanded: HashSet::new(),
            composer_stat: None,
            feedback: HashMap::new(),
            projections: Rc::default(),
            projections_pending: false,
            projections_read: false,
            unchecked_files: Vec::new(),
            projections_dirty: false,
            activity: Activity::default(),
            ticking: false,
            texts: HashMap::new(),
            prefs: chat::ChatPrefs::default(),
            steer: false,
            presented: super::presented::PresentedUi::default(),
            events: Vec::new(),
            has_more: false,
            loaded_turns: Vec::new(),
            rail: super::turn_rail::TurnRail::default(),
            jump_generation: 0,
        }
    }

    fn locked(&self) -> bool {
        self.queued.is_some() || self.submission_phase != InputPhase::Plain || self.wait_for_end
    }

    /// A prompt request is in flight; a running turn alone still accepts
    /// queued or steered input.
    pub(super) fn busy(&self) -> bool {
        self.queued.is_some() || self.submission_phase != InputPhase::Plain || self.submitting_files
    }

    /// Whether the Host's image limits are known to be there or missing.
    pub(super) fn limits_settled(&self) -> bool {
        self.projections_read
    }

    fn uploads_pending(&self) -> bool {
        self.attachments
            .iter()
            .any(|row| !matches!(row.state, Upload::Ready(_) | Upload::Inline(_)))
    }

    pub(super) fn submitted_attachments(&self) -> Vec<Value> {
        self.attachments
            .iter()
            .filter_map(|row| match &row.state {
                Upload::Ready(receipt) => Some(json!({"type": "file", "receiptId": receipt})),
                Upload::Inline(data) => Some(json!({
                    "type": "image",
                    "mediaType": row.file.type_(),
                    "data": &**data,
                    "name": row.file.name(),
                })),
                _ => None,
            })
            .collect()
    }

    /// Merge the loaded Turns with the `turnOutline` projection.
    pub(super) fn sync_rail(&mut self) {
        let projections = self.projections.borrow();
        self.rail.items =
            super::turn_rail::merge(&self.loaded_turns, projections.turn_outline.as_ref());
    }

    pub(super) fn has_rows(&self) -> bool {
        !self.lines.borrow().is_empty()
    }

    /// Re-derives the oracle turn layout and invalidates only the list rows
    /// whose content changed, so the list re-measures those rows.
    pub(super) fn sync_lines(&mut self) {
        self.echoes
            .retain(|echo| !self.activity.observed(&echo.request));
        let transcript: Vec<_> = self.echoes.iter().filter(|echo| !echo.queued).collect();
        let (next, loaded_turns) = chat::derive_lines(
            &self.transcript.rows,
            &self.expanded,
            &self.feedback,
            &self.activity,
            self.wait_for_end,
            &mut self.texts,
            self.prefs,
            self.session.as_deref(),
            &self.presented,
            &transcript,
        );
        let count_of =
            |matches: fn(&chat::ChatLine) -> bool| next.iter().filter(|l| matches(l)).count();
        crate::diagnostics::set_card_count(
            "admittedSteeringRows",
            count_of(|line| {
                matches!(
                    line,
                    ChatLine::User {
                        steering: Some(_),
                        ..
                    }
                )
            }),
        );
        crate::diagnostics::set_card_count(
            "compactionMarkers",
            count_of(|line| matches!(line, ChatLine::Compact { .. })),
        );
        crate::diagnostics::set_card_count(
            "goalCommandInputs",
            count_of(|line| matches!(line, ChatLine::GoalCommandInput(_))),
        );
        crate::diagnostics::set_card_count(
            "commandRows",
            count_of(|line| matches!(line, ChatLine::Command { .. })),
        );
        crate::diagnostics::set_card_count(
            "expandedCommands",
            count_of(|line| matches!(line, ChatLine::Command { expanded: true, .. })),
        );
        crate::diagnostics::set_card_count(
            "injectedContextGroups",
            count_of(
                |line| matches!(line, ChatLine::Summary { kinds, .. } if kinds == &[super::activity::StepKind::Context]),
            ),
        );
        crate::diagnostics::set_card_count(
            "contextInjectionRows",
            next.iter()
                .flat_map(|line| match line {
                    ChatLine::Step { member, .. } => std::slice::from_ref(member),
                    ChatLine::Summary { members, .. } => members,
                    _ => &[],
                })
                .filter(|member| member.step.kind == super::activity::StepKind::Context)
                .count(),
        );
        crate::diagnostics::set_card_count(
            "retryRows",
            count_of(|l| matches!(l, chat::ChatLine::Retry { .. })),
        );
        crate::diagnostics::set_card_count(
            "turnErrorRows",
            count_of(|l| matches!(l, chat::ChatLine::TurnError { .. })),
        );
        crate::diagnostics::set_card_count(
            "expandedInjectedContextGroups",
            count_of(
                |line| matches!(line, ChatLine::Summary { kinds, expanded: true, .. } if kinds == &[super::activity::StepKind::Context]),
            ),
        );
        crate::diagnostics::set_card_count(
            "stoppedTurnRows",
            count_of(|line| matches!(line, ChatLine::Disclosure { stopped: true, .. })),
        );
        crate::diagnostics::set_card_count(
            "stoppedReplyBadges",
            count_of(|line| matches!(line, ChatLine::Assistant { stopped: true, .. })),
        );
        crate::diagnostics::set_card_count(
            "maxTokensRows",
            count_of(|l| matches!(l, chat::ChatLine::MaxTokens { .. })),
        );
        crate::diagnostics::set_card_count(
            "hoverFooters",
            count_of(|line| {
                matches!(
                    line,
                    ChatLine::Actions {
                        hover_only: true,
                        ..
                    }
                )
            }),
        );
        crate::diagnostics::set_card_count(
            "submittedPlans",
            next.iter()
                .map(|line| match line {
                    ChatLine::Plans { plans } => plans.len(),
                    _ => 0,
                })
                .sum(),
        );
        self.loaded_turns = loaded_turns;
        self.sync_rail();
        if !next
            .iter()
            .any(|line| matches!(line, ChatLine::Live { .. }))
        {
            crate::diagnostics::set_running_status_label("");
        }
        let mut lines = self.lines.borrow_mut();
        let previous_len = lines.len();
        let kept = previous_len.min(next.len());
        let changed: Vec<usize> = (0..kept).filter(|&ix| lines[ix] != next[ix]).collect();
        *lines = next;
        let count = lines.len();
        drop(lines);
        // Older history moves every row.
        if changed.first() == Some(&0) && count > previous_len {
            self.selection.clear();
        }
        for &ix in &changed {
            self.list.remeasure(ix..ix + 1);
        }
        if count != previous_len {
            self.list.splice(kept..previous_len, count - kept);
        }
    }
}

impl Hero {
    pub(super) fn open_session(
        &mut self,
        id: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.startup_submit.is_some()
            || self.turn.busy()
            || self.leaves_side_chat(id, window, cx)
        {
            return;
        }
        self.close_panel(window, cx);
        self.close_drawer(window, cx);
        if self.turn.session.as_deref() != id || id.is_none() {
            let previous_follow = self.turn.follow_generation;
            let previous_submission = self.turn.submission_generation;
            let next_draft = self.turn.draft_revision + 1;
            let prefs = self.turn.prefs;
            let previous_session = self.turn.session.clone();
            if let Some(previous) = previous_session.clone() {
                match self.turn.follow.position(&self.turn.list) {
                    Some(position) => self.reading_positions.insert(previous, position),
                    None => self.reading_positions.remove(&previous),
                };
            }
            self.store_draft();
            self.subagents.enter(id);
            self.turn = Turn::new();
            if !self.embedded() {
                super::steps::reset();
                super::tool_cards::reset();
            }
            self.turn.follow = super::follow::Follow::restoring(
                id.and_then(|id| self.reading_positions.get(id).copied()),
            );
            self.turn.prefs = prefs;
            self.turn.follow_generation = previous_follow + 1;
            self.turn.submission_generation = previous_submission + 1;
            self.turn.draft_revision = next_draft;
            self.restore_draft(id);
            if let Some(id) = id {
                self.turn.session = Some(id.to_owned());
                self.follow_session(id.to_owned(), window, cx);
                self.preview_history(id, window, cx);
                self.fetch_prompt_suggestion(id.to_owned(), window, cx);
            }
            self.acknowledge_open_session(window, cx);
            if !self.embedded() {
                self.switch_panels(previous_session, window, cx);
            }
            self.session_panel_motion = None;
            self.session_panel_overlay_motion = None;
            if self.header_menu == Some(super::header_menus::HeaderMenu::Panel) {
                self.header_menu = None;
            }
            self.reset_dock();
            self.trigger.reset();
            self.permission.reset();
            self.close_trajectory();
            crate::diagnostics::reset_transcript();
            crate::diagnostics::set_running_status_label("");
            self.sync_composer(window, cx);
            self.publish_sessions(window, cx);
            self.focus_composer(window, cx);
            if self
                .turn
                .attachments
                .iter()
                .any(|file| matches!(file.state, Upload::Queued))
            {
                self.start_uploads(window, cx);
            }
        }
        cx.notify();
    }

    /// The oracle editor takes the focus whenever it mounts.
    pub(super) fn focus_composer(&self, window: &mut Window, cx: &App) {
        let editor = self.composer.read(cx).editor();
        window.focus(&gpui::Focusable::focus_handle(editor.read(cx), cx));
    }

    /// Keep the unsent message of the conversation being left. A conversation
    /// that has not started shares its message with the next new one.
    fn store_draft(&mut self) {
        let key = self
            .turn
            .session
            .clone()
            .filter(|_| self.turn.has_rows())
            .unwrap_or_default();
        let draft = std::mem::take(&mut self.turn.draft);
        let mut files = std::mem::take(&mut self.turn.attachments);
        for file in &mut files {
            // Receipts belong to one session, and progress reports only reach
            // the open one.
            if key.is_empty() || matches!(file.state, Upload::Uploading(_)) {
                file.state = Upload::Queued;
            }
        }
        if draft.is_empty() && files.is_empty() {
            self.drafts.remove(&key);
        } else {
            self.drafts.insert(key, (draft, files));
        }
    }

    fn restore_draft(&mut self, id: Option<&str>) {
        if let Some((draft, files)) = self.drafts.remove(id.unwrap_or_default()) {
            self.turn.draft = draft;
            self.turn.attachments = files;
        }
    }

    /// Whether the open session's turn is still running.
    pub(super) fn turn_running(&self) -> bool {
        self.turn.wait_for_end
    }

    pub(super) fn sync_composer(&self, window: &Window, cx: &mut Context<Self>) {
        let mut props = Self::composer_props(self.column_width(window), cx);
        props.facts.draft_rev = self.turn.draft_revision;
        if self.startup_composer_waiting() {
            if self.startup_submit.is_some() {
                props.facts.phase = InputPhase::Submitting;
            }
            self.composer.update(cx, |input, cx| {
                input.update_with_draft(props, &self.turn.draft, cx)
            });
            return;
        }
        props.facts.session_present = self.turn.session.is_some();
        props.facts.hero_seats = self.turn.session.is_none();
        let needs_workspace = self.turn.session.is_none() && self.selected_workspace.is_none();
        props.facts.inert = needs_workspace;
        props.facts.workspace_trigger_available = needs_workspace && !self.turn.busy();
        props.facts.workspace_picker_open = self.workspace_open;
        if needs_workspace {
            props.facts.owner_placeholder = Some(cx.t(
                dsh_ui_prelude::locale::ns::CONVERSATION,
                "placeholder.workspace",
            ));
        }
        props.facts.suggestion = self.shown_prompt_suggestion().map(|text| text.to_owned().into());
        props.facts.submission_pending = self.turn.busy();
        props.facts.reduced_motion = super::motion::reduced();
        props.facts.attachment_count = self.turn.attachments.len();
        props.facts.uploads_pending = self.turn.uploads_pending();
        props.facts.uploads_held_text = self.uploads_held_text(cx);
        props.facts.queue_len = self.queued_rows().len();
        props.facts.plan_active = self
            .turn
            .projections
            .borrow()
            .plan
            .is_some_and(super::dock::PlanProjection::target);
        props.facts.running = if self.turn.submission_phase == InputPhase::Sending {
            self.turn.activity.is_running()
        } else {
            self.turn.wait_for_end
        };
        let continuable = self.turn.session.is_some() && self.turn.activity.continuable();
        props.facts.retryable_failure = continuable;
        props.facts.retry_available = continuable;
        props.facts.history_open = self.turn.session.is_some();
        props.facts.cancel_denied = !self.turn.wait_for_end;
        props.facts.busy_enter = match self.settings.general.busy_enter {
            dsh_client_ui_settings_general::units::u158b::general_controls::BusyEnterBehavior::Steer => {
                dsh_client_ui_core::composer::InputSubmitMode::Steer
            }
            _ => dsh_client_ui_core::composer::InputSubmitMode::Queue,
        };
        if self.turn.has_rows() {
            props.variant = InputBarVariant::Docked;
            if !needs_workspace {
                props.facts.owner_placeholder = None;
            }
        }
        props.facts.command_menu_open = self.trigger.open();
        props.facts.enter_claimed = self.trigger.open();
        props.facts.claim = self.trigger.claim.as_ref().map(|(claim, _)| {
            dsh_client_ui_core::composer::CommandClaim {
                name: claim.name.clone(),
                token: claim.token.clone(),
                hint: claim.hint.clone(),
                attachments: Some(claim.attachments),
            }
        });
        props.facts.toast = self.trigger.toast.clone();
        props.facts.phase = match self.turn.submission_phase {
            InputPhase::Plain if self.startup_submit.is_some() => InputPhase::Submitting,
            InputPhase::Plain if props.facts.claim.is_some() => InputPhase::Claimed,
            phase => phase,
        };
        let (menu, menu_copy) = self.trigger_view(cx);
        self.trigger.menu_scroll.reveal_active(&menu);
        let menu_scroll = self.trigger.menu_scroll.clone();
        crate::diagnostics::set_trigger_rows(
            menu.groups.iter().map(|group| group.rows.len()).sum(),
        );
        let menu_owner = cx.weak_entity();
        let projections = self.turn.projections.clone();
        // A subagent's model is chosen by its parent.
        let child = self
            .turn
            .session
            .as_deref()
            .is_some_and(|session| self.subagents.address_of(session).is_some());
        let catalog = self.model_catalog.clone();
        let model_menu = self.model_menu_view();
        let model_space = self.composer.read(cx).model_space();
        let hero = cx.weak_entity();
        let attachment_rows = self.turn.attachments.clone();
        // Card inner row: the card shrinks inside the column's side insets.
        let column = self.column_width(window);
        let card = self.card_width(window).min(column - 2.0 * cm::SIDE_CLEARANCE);
        let compact = card - 16.0 <= chat::PERMISSION_LABEL_MIN_ROW;
        let compact_usage = self.turn.prefs.compact_usage;
        let hero_defaults = self.turn.session.is_none();
        let default_permission = hero_defaults.then(|| {
            self.settings
                .general
                .permission
                .clone()
                .unwrap_or_else(|| "workspace-write".to_owned())
        });
        let permission = self.permission.clone();
        // The original's `PermissionSelect` renders nothing while the Host's
        // permission catalog is unavailable, which is the case during an outage.
        let offline = matches!(
            self.link,
            super::connection::Link::Connecting | super::connection::Link::Disconnected
        );
        let plan_seat = self.plan_seat_state();
        let plan_owner = cx.weak_entity();
        let voice = self.voice.view();
        let voice_expanded = self.voice.expanded();
        let composer_stat = self.turn.composer_stat;
        let viewport = window.viewport_size();
        let viewport = dsh_client_ui_conversation::units::u117c::PopoverViewport::new(
            viewport.width.into(),
            viewport.height.into(),
        );
        let plugin_activity = self.plugin_activity.clone();
        props.facts.activity_expanded = voice_expanded || (voice.is_none() && plugin_activity.get());
        if let Some(style) = &self.composer_restyle {
            props.facts.text_max_height = style.text_max_height(window.viewport_size().height.into());
            props.facts.text_scroll_min_height = style.scroll_min_height;
            props.facts.text_input_min_height = style.input_min_height;
        }
        props.render_slot = Some(Box::new(move |slot, locked, _, cx| {
            use dsh_client_ui_conversation::units::u119c::InputBarSlot;
            let values = projections.borrow();
            match slot {
                InputBarSlot::Attachments => {
                    composer_files::rail(
                        &attachment_rows,
                        values.image_limits.as_ref(),
                        locked,
                        &hero,
                        cx,
                    )
                }
                InputBarSlot::Permission if offline => None,
                InputBarSlot::Permission => chat::permission_chip(
                    &values,
                    compact,
                    default_permission.as_deref(),
                    &permission,
                    locked,
                    hero.clone(),
                    cx,
                ),
                InputBarSlot::Plan => {
                    super::dock::plan_chip(&values, locked, plan_seat, plan_owner.clone(), cx)
                }
                InputBarSlot::Model if child => None,
                InputBarSlot::Model => super::model_menu::chip(
                    &values,
                    catalog.borrow().as_ref(),
                    &model_menu,
                    model_space.get(),
                    hero.clone(),
                    cx,
                ),
                InputBarSlot::Left => composer_row_seat(COMPOSER_LEFT, "conversation.input.left", json!({}), None),
                InputBarSlot::Right => composer_row_seat(COMPOSER_RIGHT, "conversation.input.right", json!({}), None),
                // The single activity seat: the native voice control when present, else a plugin's entry.
                InputBarSlot::Activity if voice.is_none() => {
                    let active = plugin_activity.clone();
                    composer_row_seat(
                        COMPOSER_ACTIVITY,
                        "conversation.input.activity",
                        json!({ "locked": locked, "onActiveChange": { "$callback": "activeChange" } }),
                        Some(Rc::new(move |name, args, cx| {
                            if name == "activeChange" {
                                active.set(args.first().and_then(Value::as_bool).unwrap_or(false));
                                cx.refresh_windows();
                            }
                        })),
                    )
                }
                InputBarSlot::Activity => voice.as_ref().map(|view| {
                    gpui::div()
                        .relative()
                        .child(view.clone())
                        .child(
                            gpui::canvas(
                                |_, _, _| (),
                                |bounds, (), _, _| {
                                    crate::diagnostics::set_voice_control_bounds(bounds)
                                },
                            )
                            .absolute()
                            .inset_0(),
                        )
                        .into_any_element()
                }),
                InputBarSlot::Dock => chat::stats_pills(
                    &values,
                    compact_usage,
                    voice_expanded,
                    composer_stat,
                    viewport,
                    &hero,
                    cx,
                ),
                InputBarSlot::Overlay => super::trigger::overlay(
                    &menu,
                    &menu_copy,
                    menu_owner.clone(),
                    menu_scroll.clone(),
                ),
                _ => None,
            }
        }));
        self.composer.update(cx, |input, cx| {
            input.update_with_draft(props, &self.turn.draft, cx)
        });
        crate::diagnostics::set_draft_bytes(self.turn.draft.len());
    }

    /// Re-sync the composer when a composer seat plugin changes the text
    /// layout or its activity state.
    pub(super) fn sync_composer_plugins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let restyle = super::plugin_bridge::composer_restyle(&COMPOSER_SEATS);
        let activity = self.plugin_activity.get();
        if restyle != self.composer_restyle || activity != self.plugin_activity_shown {
            self.composer_restyle = restyle;
            self.plugin_activity_shown = activity;
            cx.defer_in(window, |hero, window, cx| hero.sync_composer(window, cx));
        }
    }

    pub(super) fn submit(
        &mut self,
        draft: &str,
        steer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.startup_composer_waiting() {
            if self.startup_submit.is_none() && !draft.trim().is_empty() {
                self.startup_submit = Some((draft.to_owned(), steer));
                if self.presets.current.is_empty() {
                    self.load_presets(window, cx);
                }
                self.sync_composer(window, cx);
            }
            return;
        }
        if self.startup_submit.is_some()
            || self.turn.busy()
            || self.turn.uploads_pending()
            || (draft.trim().is_empty() && self.turn.attachments.is_empty())
        {
            return;
        }
        self.submit_text(draft, steer, window, cx);
    }

    pub(super) fn startup_composer_waiting(&self) -> bool {
        self.startup_composer && !(self.workspace_baseline_ready && self.sessions.baseline_ready)
    }

    pub(super) fn reconcile_startup_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.startup_composer || self.startup_composer_waiting() {
            return;
        }
        self.startup_composer = false;
        if self.startup_submit.is_none() && !self.turn.draft.is_empty() {
            self.track_trigger(window, cx);
        }
        self.sync_composer(window, cx);
        self.flush_startup_submit(window, cx);
    }

    pub(super) fn flush_startup_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let destination_ready = !self.startup_composer_waiting()
            && (self.turn.session.is_some() || self.session_create_destination().is_some())
            && self._mux.is_some()
            && !self.turn.busy();
        if let Some((draft, steer)) =
            take_startup_submit(&mut self.startup_submit, destination_ready)
        {
            self.turn.startup_submitted_draft = Some(draft.clone());
            self.submit(&draft, steer, window, cx);
            self.sync_composer(window, cx);
        }
        if self.turn.create_when_ready && self.session_create_destination().is_some() {
            self.ensure_composer_session(window, cx);
        }
    }

    fn session_create_destination(&self) -> Option<(&str, &str)> {
        if !self.workspace_baseline_ready {
            return None;
        }
        session_create_destination(self.selected_workspace.as_deref(), &self.presets.current)
    }

    /// Continue the failed turn: an empty queued prompt, like the oracle's `retry`.
    pub(super) fn retry_continuation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn.busy() || !self.turn.activity.continuable() {
            return;
        }
        self.turn.follow.start();
        self.turn.submission_generation += 1;
        self.turn.queued = Some(String::new());
        self.send_prompt(window, cx);
    }

    fn submit_text(
        &mut self,
        draft: &str,
        steer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_prompt_suggestion();
        if let Some(session) = self.turn.session.clone()
            && let Some(command) = self.command_line(draft)
        {
            self.submit_command(session, command, window, cx);
            self.sync_composer(window, cx);
            return;
        }
        self.turn.steer = steer && self.turn.wait_for_end;
        if draft.len() > MAX_PROMPT_BYTES {
            self.turn_failed(
                format!("prompt exceeded {MAX_PROMPT_BYTES} bytes"),
                window,
                cx,
            );
            return;
        }
        self.turn.follow.start();
        self.turn.submission_generation += 1;
        let text = draft.trim().to_owned();
        self.echo_prompt(&text);
        self.turn.queued = Some(text);
        self.sync_composer(window, cx);
        if let Some(id) = self.turn.session.clone() {
            if self.turn.snapshot_ready {
                self.send_prompt(window, cx);
            } else if self.turn.carrier.is_none() {
                self.follow_session(id, window, cx);
            }
            return;
        }
        self.ensure_composer_session(window, cx);
    }

    /// Prepare the row that shows a sent message in the transcript or in the
    /// queue strip once the Host accepts it. A command line has rows of its own.
    fn echo_prompt(&mut self, text: &str) {
        let queued = self.turn.wait_for_end && !self.turn.steer;
        let child = self
            .turn
            .session
            .as_deref()
            .is_some_and(|id| self.subagents.address_of(id).is_some());
        let empty = text.is_empty() && self.turn.attachments.is_empty();
        if child || empty || text.starts_with('/') {
            return;
        }
        let request = uuid::Uuid::new_v4().to_string();
        self.turn.echoes.push(chat::Echo {
            request: request.clone(),
            text: text.to_owned().into(),
            attached: super::message_images::from_files(&self.turn.attachments),
            time: crate::platform::date_now() as i64,
            queued,
            accepted: false,
        });
        self.turn.unaccepted = Some(request);
    }

    /// Drop the row of a message the Host never accepted.
    fn withdraw_echo(&mut self) {
        let Some(request) = self.turn.unaccepted.take() else {
            return;
        };
        self.turn.echoes.retain(|echo| echo.request != request);
    }

    pub(super) fn choose_composer_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.accepts_files() {
            return;
        }
        let picker = match attachments::pick_files(cx) {
            Ok(picker) => picker,
            Err(error) => {
                log::warn!("file chooser: {error}");
                return;
            }
        };
        let generation = self.turn.follow_generation;
        cx.spawn_in(window, async move |owner, cx| {
            let files = picker.await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if hero.turn.follow_generation == generation {
                    hero.add_files(files, window, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn change_attachment(
        &mut self,
        id: uuid::Uuid,
        retry: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.turn.busy() {
            return;
        }
        if retry {
            if let Some(row) = self.turn.attachments.iter_mut().find(|row| row.id == id)
                && matches!(row.state, Upload::Failed(_))
            {
                row.state = Upload::Queued;
            }
            self.start_uploads(window, cx);
        } else {
            self.turn.attachments.retain(|row| row.id != id);
        }
        self.sync_composer(window, cx);
    }

    pub(super) fn start_uploads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            self.ensure_composer_session(window, cx);
            return;
        };
        let child = self.subagents.address_of(&session).is_some();
        for row in &mut self.turn.attachments {
            if !matches!(row.state, Upload::Queued) {
                continue;
            }
            row.state = Upload::Uploading(None);
            let Attachment { id, file, .. } = row.clone();
            if child {
                cx.spawn_in(window, async move |owner, cx| {
                    let data = attachments::inline(&file).await;
                    let _ = owner.update_in(cx, |hero, window, cx| {
                        if let Some(row) =
                            hero.turn.attachments.iter_mut().find(|row| row.id == id)
                        {
                            row.state = data.map_or(Upload::Failed(None), Upload::Inline);
                        }
                        hero.sync_composer(window, cx);
                    });
                })
                .detach();
                continue;
            }
            let session = session.clone();
            cx.spawn_in(window, async move |owner, cx| {
                let progress_owner = owner.clone();
                let mut progress_cx = cx.clone();
                let result = attachments::upload(&session, &file, move |progress| {
                    let _ = progress_owner.update_in(&mut progress_cx, |hero, window, cx| {
                        if let Some(row) = hero.turn.attachments.iter_mut().find(|row| row.id == id)
                            && let Upload::Uploading(previous) = &mut row.state
                            && *previous != Some(progress)
                        {
                            *previous = Some(progress);
                            hero.sync_composer(window, cx);
                        }
                    });
                })
                .await;
                let _ = owner.update_in(cx, |hero, window, cx| {
                    let Some(row) = hero.turn.attachments.iter_mut().find(|row| row.id == id)
                    else {
                        return;
                    };
                    row.state = match result {
                        Ok(receipt) => Upload::Ready(receipt),
                        Err(error) => {
                            log::warn!("file upload: {}", error.message);
                            Upload::Failed(error.refusal)
                        }
                    };
                    hero.sync_composer(window, cx);
                });
            })
            .detach();
        }
    }

    pub(super) fn ensure_composer_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.startup_composer_waiting()
            || self.startup_submit.is_some()
            || self.turn.creating
            || self.turn.session.is_some()
        {
            return;
        }
        let Some((workspace, preset)) = self.session_create_destination() else {
            self.turn.create_when_ready = true;
            self.load_presets(window, cx);
            return;
        };
        let mut request = json!({ "workspaceId": workspace, "agentPreset": preset });
        self.turn.create_when_ready = false;
        self.turn.creating = true;
        let generation = self.turn.follow_generation;
        let mut reused = false;
        if let Some(blank) = self.reusable_blank(&self.presets.current) {
            request["sessionId"] = json!(blank);
            reused = true;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result =
                transport::unary::<CreatedSession>("session/create", json!({ "request": request }))
                    .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.turn.follow_generation != generation {
                    return;
                }
                this.turn.creating = false;
                match result {
                    Ok(session) => {
                        this.turn.session = Some(session.session_id.clone());
                        // The Host pinned a reused blank's permission when it
                        // made it; the default may have changed since.
                        if reused {
                            this.pin_default_permission();
                        }
                        if let Some((provider, model, effort)) = this.turn.pending_model.take() {
                            this.select_model(provider, model, effort, window, cx);
                        }
                        if let Some(enabled) = this.turn.pending_team.take() {
                            this.save_team(session.session_id.clone(), enabled, window, cx);
                        }
                        this.start_uploads(window, cx);
                        this.watch_terminals(session.session_id.clone(), window, cx);
                        this.follow_session(session.session_id, window, cx);
                        this.refresh_sessions(window, cx);
                    }
                    Err(error) => {
                        this.turn.unchecked_files.clear();
                        for row in &mut this.turn.attachments {
                            if matches!(row.state, Upload::Queued) {
                                row.state = Upload::Failed(None);
                            }
                        }
                        // The original creates the Session inside its prompt call, so
                        // a lost connection reports as a failed prompt.
                        this.submission_failed(&error);
                        this.show_warning_toast(prompt_transport_text(&error).into(), window, cx);
                        this.sync_composer(window, cx);
                    }
                }
            });
        })
        .detach();
    }

    pub(super) fn follow_session(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.turn.follow_generation += 1;
        let generation = self.turn.follow_generation;
        let owner = cx.weak_entity();
        let failed_owner = owner.clone();
        let target = window.to_async(cx);
        let failed_target = target.clone();
        let args = json!({
            "request": initial_follow_request(self.subagents.wire_address(&id)),
        });
        let result = Mux::open(
            &[(FOLLOW, args)],
            move |_, value| {
                let _ = target.clone().update(|window, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        if this.turn.follow_generation == generation {
                            this.receive_session(value, window, cx);
                        }
                    });
                });
            },
            move |error| {
                let _ = failed_target.clone().update(|window, cx| {
                    let _ = failed_owner.update(cx, |this, cx| {
                        if this.turn.follow_generation == generation {
                            this.turn.snapshot_ready = false;
                            this.turn_failed(error, window, cx);
                        }
                    });
                });
            },
        );
        match result {
            Ok(carrier) => self.turn.carrier = Some(carrier),
            Err(error) => self.turn_failed(error, window, cx),
        }
    }

    /// Replace the session's events and activity with the `records` and
    /// `hasMore` of a follow snapshot or `session/events` page.
    fn replace_records(&mut self, value: &Value) {
        let records = value
            .get("records")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        self.turn.has_more = value
            .get("hasMore")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        self.turn.events = records
            .iter()
            .filter_map(|record| serde_json::to_string(record.get("event").unwrap_or(record)).ok())
            .collect();
        self.turn.activity.clear();
        let cwd = self
            .turn
            .session
            .as_deref()
            .and_then(|id| self.sessions.cwd_of(id));
        self.turn.activity.set_cwd(cwd);
        for record in records {
            self.turn
                .activity
                .apply(record.get("event").unwrap_or(record));
        }
    }

    /// Show the newest `session/events` page of a top-level Session while its
    /// `session/follow` opens, which a Host still booting answers only once
    /// its backend is ready. The follow snapshot replaces these rows; a page
    /// read after it, or for a session no longer open, is dropped.
    fn preview_history(&mut self, id: &str, window: &Window, cx: &mut Context<Self>) {
        let address = self.subagents.wire_address(id);
        if address.get("kind").and_then(Value::as_str) != Some("session") {
            return;
        }
        let generation = self.turn.follow_generation;
        cx.spawn_in(window, async move |this, cx| {
            let page = transport::unary::<Value>(
                "session/events",
                json!({ "request": initial_history_request(address) }),
            )
            .await;
            let _ = this.update(cx, |this, cx| {
                if this.turn.follow_generation != generation || this.turn.snapshot_ready {
                    return;
                }
                match page {
                    Ok(page) => this.show_history_page(page, cx),
                    Err(error) => log::warn!("session/events: {error}"),
                }
            });
        })
        .detach();
    }

    fn show_history_page(&mut self, page: Value, cx: &mut Context<Self>) {
        let events = page
            .get("records")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|record| {
                serde_json::from_value(record.get("event").unwrap_or(record).clone()).ok()
            })
            .collect::<Vec<dsh_client_ui_core::conversation::browser::SessionWireEvent>>();
        self.turn.history_preview = true;
        self.replace_records(&page);
        self.turn.transcript.replace_events(&events);
        self.turn.sync_lines();
        if self.turn.activity.all_presented().next().is_some() {
            self.load_present_host(cx);
        }
        cx.notify();
    }

    pub(super) fn receive_session(
        &mut self,
        mut value: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if value.get("type").and_then(Value::as_str) == Some("snapshot")
            && let Some(records) = value.get_mut("records").and_then(Value::as_array_mut)
        {
            for record in records.iter_mut().filter_map(Value::as_object_mut) {
                record
                    .entry("type")
                    .or_insert_with(|| Value::String("event".into()));
            }
        }
        match value.get("type").and_then(Value::as_str) {
            Some("snapshot") => self.replace_records(&value),
            Some("event") => {
                if let Some(event) = value.get("event") {
                    self.turn.activity.apply(event);
                    if let Ok(raw) = serde_json::to_string(event) {
                        self.turn.events.push(raw);
                    }
                }
            }
            _ => {}
        }
        let queue_changed = value.pointer("/event/type").and_then(Value::as_str)
            == Some("agent/inbox/spliced");
        self.sync_queue();
        // Todo, plan and goal events change the composer dock mid-turn, and a
        // new turn clears the previous turn's list.
        let dock_event = value.get("type").and_then(Value::as_str) == Some("event")
            && value
                .pointer("/event/type")
                .and_then(Value::as_str)
                .is_some_and(|kind| {
                    kind == "turn/start"
                        || kind.starts_with("todo/")
                        || kind.starts_with("plan/")
                        || kind.starts_with("goal/")
                        || kind == "subagent/catalog"
                });
        let frame: SessionFollowFrame = match serde_json::from_value(value) {
            Ok(frame) => frame,
            Err(error) => {
                self.turn.snapshot_ready = false;
                self.turn_failed(format!("{FOLLOW}: {error}"), window, cx);
                return;
            }
        };
        let opened = matches!(frame, SessionFollowFrame::Snapshot { .. });
        let ended = matches!(&frame, SessionFollowFrame::Event { event }
            if event.event_type == "turn/end");
        let sidebar_turn = match &frame {
            SessionFollowFrame::Event { event } if event.event_type == "turn/start" || ended => {
                Some((event.time, !ended))
            }
            _ => None,
        };
        let sidebar_title = match &frame {
            SessionFollowFrame::Event { event } if event.event_type == "session/title" => event
                .data
                .get("title")
                .and_then(serde_json::Value::as_str)
                .map(|title| SharedString::from(title.to_owned())),
            _ => None,
        };
        let step_ended = matches!(&frame, SessionFollowFrame::Event { event }
            if event.event_type == "step/end");
        let directory_changed = matches!(&frame, SessionFollowFrame::Event { event }
            if event.event_type == "workspace-root/change");
        let had_rows = self.turn.has_rows();
        self.turn.transcript.apply_frame(frame);
        if let Some((time, running)) = sidebar_turn {
            self.note_sidebar_turn(time, running, window, cx);
        }
        if let Some(title) = sidebar_title {
            self.note_sidebar_title(title, window, cx);
        }
        // Before the rows are derived: a failed Turn has no finished reply to
        // tell them that it is over.
        if ended {
            self.turn.wait_for_end = false;
        }
        self.turn.sync_lines();
        if self.turn.activity.all_presented().next().is_some() {
            self.load_present_host(cx);
        }
        // A turn already running when the session opens, or started elsewhere,
        // still locks the composer and ticks the live row.
        if self.turn.activity.is_running() && !self.turn.wait_for_end {
            self.turn.wait_for_end = true;
            self.start_ticker(window, cx);
            self.turn.sync_lines();
        }
        if ended || opened || dock_event || step_ended || directory_changed {
            self.refresh_projections(window, cx);
        }
        if ended || opened || dock_event {
            self.load_changes(window, cx);
        }
        if ended {
            crate::diagnostics::mark_turn_completed();
            self.refresh_sessions(window, cx);
        }
        if opened {
            // The follow snapshot from the activated agent, after any history
            // page shown while the Host booted.
            #[cfg(not(target_arch = "wasm32"))]
            crate::mark("content.followed");
            super::plugin_bridge::content_settled();
            // A newly opened session starts at its floor, on the latest Turn;
            // a reader who scrolled the history page shown before keeps place.
            if !self.turn.snapshot_ready && !std::mem::take(&mut self.turn.history_preview) {
                self.turn.rail.reader_scrolled = false;
            }
            self.turn.snapshot_ready = true;
            self.dispatch_permission(window, cx);
            let plus = std::mem::take(&mut self.turn.pending_plus_menu);
            if self.turn.queued.is_some() {
                self.send_prompt(window, cx);
            } else if plus {
                self.toggle_plus_menu(window, cx);
            } else {
                self.track_trigger(window, cx);
            }
        }
        if opened || queue_changed || sidebar_turn.is_some() || self.turn.has_rows() != had_rows {
            self.sync_composer(window, cx);
        }
        cx.notify();
    }

    /// Send the prompt waiting on a permission or model switch, if any.
    pub(super) fn send_queued_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn.queued.is_some() {
            self.send_prompt(window, cx);
        }
    }

    fn send_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.turn.session.clone() else {
            return;
        };
        // Like a model switch, a permission switch lands before the prompt
        // that follows it; the prompt stays queued until then.
        if self.turn.selecting_model > 0 || self.permission.saving.is_some() {
            return;
        }
        let Some(text) = self.turn.queued.take() else {
            return;
        };
        if self.needs_command_catalog(&session_id, &text) {
            let generation = self.turn.submission_generation;
            self.turn.submission_phase = InputPhase::Adjudicating;
            self.sync_composer(window, cx);
            cx.spawn_in(window, async move |owner, cx| {
                let command = Self::resolve_uncached_command(&session_id, &text).await;
                let _ = owner.update_in(cx, |hero, window, cx| {
                    if hero.turn.submission_generation != generation
                        || hero.turn.submission_phase != InputPhase::Adjudicating
                    {
                        return;
                    }
                    hero.turn.submission_phase = InputPhase::Plain;
                    match command {
                        Ok(Some(command)) => {
                            hero.submit_command(session_id, command, window, cx);
                            hero.sync_composer(window, cx);
                        }
                        Ok(None) => hero.send_prompt_text(session_id, text, window, cx),
                        Err(error) => hero.turn_failed(error, window, cx),
                    }
                });
            })
            .detach();
        } else if let Some(command) = self.command_line(&text) {
            self.submit_command(session_id, command, window, cx);
            self.sync_composer(window, cx);
        } else {
            self.send_prompt_text(session_id, text, window, cx);
        }
    }

    fn send_prompt_text(
        &mut self,
        session_id: String,
        text: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let generation = self.turn.submission_generation;
        let request_id = self
            .turn
            .unaccepted
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        if !self.turn.wait_for_end {
            self.turn.opening_request = Some(request_id.clone());
        }
        self.turn.submission_phase = InputPhase::Sending;
        self.turn.wait_for_end = true;
        self.sync_composer(window, cx);
        self.start_ticker(window, cx);
        let mut content: Vec<Value> = self.turn.submitted_attachments().into_iter().collect();
        if !text.is_empty() {
            content.push(json!({"type": "text", "text": text}));
        }
        let mode = if std::mem::take(&mut self.turn.steer) {
            "steer"
        } else {
            "queue"
        };
        let child = self.subagents.address_of(&session_id).is_some();
        let (session_key, mode_key) = if child {
            ("childSessionId", "delivery")
        } else {
            ("sessionId", "mode")
        };
        let mut request = json!({
            "requestId": request_id,
            "content": content,
        });
        request[session_key] = json!(session_id);
        request[mode_key] = json!(mode);
        if let Some(zone) = resolved_client_time_zone() {
            request["clientTimeZone"] = json!(zone);
        }
        cx.spawn_in(window, async move |this, cx| {
            let args = json!({ "request": request });
            let result = if child {
                transport::unary_result::<Value>("subagents/prompt", args)
                    .await
                    .map(|_| Some(AcceptedPrompt { accepted: true }))
            } else {
                transport::unary_result::<AcceptedPrompt>("session/prompt", args).await
            };
            let _ = this.update_in(cx, |this, window, cx| {
                // A detached carrier can fail before the unary reply arrives.
                // Its reply must leave a newer submission's state alone.
                if this.turn.submission_generation != generation {
                    return;
                }
                this.turn.submission_phase = InputPhase::Plain;
                match result {
                    Ok(Some(AcceptedPrompt { accepted: true })) => {
                        this.turn.clear_submitted_draft();
                        if let Some(request) = this.turn.unaccepted.take()
                            && let Some(echo) = this
                                .turn
                                .echoes
                                .iter_mut()
                                .find(|echo| echo.request == request)
                        {
                            echo.accepted = true;
                            this.turn.sync_lines();
                            this.sync_queue();
                        }
                        this.turn.attachments.clear();
                        this.sync_composer(window, cx);
                    }
                    Ok(_) => this.turn_failed("Host did not accept the prompt".into(), window, cx),
                    Err(UnaryFailure::Transport(error)) => {
                        this.submission_failed(&error);
                        this.show_warning_toast(prompt_transport_text(&error).into(), window, cx);
                        this.sync_composer(window, cx);
                    }
                    Err(UnaryFailure::Remote(error)) => {
                        this.submission_failed(&error.to_string());
                        let limits = this.turn.projections.borrow().image_limits.clone();
                        let text = prompt_error_text(&error, limits.as_ref(), cx);
                        this.show_composer_toast(text, window, cx);
                        this.sync_composer(window, cx);
                    }
                }
            });
        })
        .detach();
    }

    fn turn_failed(&mut self, error: String, window: &mut Window, cx: &mut Context<Self>) {
        self.submission_failed(&error);
        self.show_composer_toast(error.into(), window, cx);
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Return to the draft that was being sent.
    fn submission_failed(&mut self, error: &str) {
        log::warn!("{error}");
        self.turn.startup_submitted_draft = None;
        self.turn.queued = None;
        self.turn.pending_plus_menu = false;
        self.turn.pending_model = None;
        self.turn.pending_team = None;
        self.permission.reset();
        self.turn.submission_phase = InputPhase::Plain;
        self.turn.wait_for_end = false;
        self.withdraw_echo();
    }

    /// Fetch the file summaries announced by `workspace/changes` events.
    fn load_changes(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.turn.session.clone() else {
            return;
        };
        let missing = self.turn.activity.missing_changes();
        if missing.is_empty() {
            return;
        }
        let generation = self.turn.follow_generation;
        cx.spawn_in(window, async move |this, cx| {
            #[derive(Deserialize)]
            struct File {
                display: String,
                path: String,
                #[serde(default)]
                added: u64,
                #[serde(default)]
                deleted: u64,
                #[serde(default)]
                binary: bool,
                #[serde(default)]
                oversized: bool,
            }
            #[derive(Deserialize)]
            struct Summary {
                cwd: String,
                files: Vec<File>,
            }
            for (turn, seq) in missing {
                let result = transport::unary::<Option<Summary>>(
                    "workspaceChanges/summary",
                    json!({ "sessionId": session_id, "seq": seq }),
                )
                .await;
                let files = match result {
                    Ok(Some(summary)) => summary
                        .files
                        .into_iter()
                        .take(64)
                        .map(|file| super::activity::ChangedFile {
                            display: file.display.into(),
                            path: dsh_client_ui_deliverables::units::u167a::wire::resolve_workspace_path(
                                Some(&summary.cwd),
                                &file.path,
                            )
                            .into(),
                            added: file.added,
                            deleted: file.deleted,
                            uncounted: if file.binary {
                                Some("changes.binary")
                            } else if file.oversized {
                                Some("changes.oversized")
                            } else {
                                None
                            },
                        })
                        .collect(),
                    Ok(None) => Vec::new(),
                    Err(error) => {
                        log::warn!("{error}");
                        continue;
                    }
                };
                let keep = this
                    .update(cx, |this, cx| {
                        if this.turn.follow_generation != generation {
                            return false;
                        }
                        this.turn.activity.set_changes(turn, files);
                        this.turn.sync_lines();
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    /// Repaint once a second while a turn runs so the live elapsed label advances.
    fn start_ticker(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.turn.ticking {
            return;
        }
        self.turn.ticking = true;
        let generation = self.turn.follow_generation;
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                let keep = this
                    .update(cx, |this, cx| {
                        if this.turn.follow_generation != generation || !this.turn.wait_for_end {
                            this.turn.ticking = false;
                            return false;
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn refresh_projections(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.turn.session.clone() else {
            return;
        };
        if self.turn.projections_pending {
            self.turn.projections_dirty = true;
            return;
        }
        self.turn.projections_pending = true;
        let generation = self.turn.follow_generation;
        cx.spawn_in(window, async move |this, cx| {
            #[derive(Deserialize)]
            struct Projections {
                #[serde(default)]
                values: Value,
            }
            let result = transport::unary::<Projections>(
                "session/projections",
                json!({ "request": { "sessionId": session_id } }),
            )
            .await
            .and_then(|read| {
                let values = ProjectionValues::deserialize(&read.values)
                    .map_err(|error| format!("session/projections: {error}"))?;
                Ok((values, read.values))
            });
            let _ = this.update_in(cx, |this, window, cx| {
                if this.turn.follow_generation != generation {
                    return;
                }
                this.turn.projections_pending = false;
                this.turn.projections_read = true;
                match result {
                    Ok((values, wire)) => {
                        crate::diagnostics::note_projection_refresh(Ok(()));
                        *this.turn.projections.borrow_mut() = values;
                        this.adopt_subagents(&session_id, wire, window, cx);
                        this.turn.sync_rail();
                        this.sync_goal_activation(window, cx);
                        if this.model_catalog.borrow().is_none() {
                            this.load_model_names(window, cx);
                        }
                        this.sync_composer(window, cx);
                        cx.notify();
                    }
                    Err(error) => {
                        crate::diagnostics::note_projection_refresh(Err(&error));
                        log::warn!("{error}");
                    }
                }
                let files = std::mem::take(&mut this.turn.unchecked_files);
                this.admit_files(files, window, cx);
                if std::mem::take(&mut this.turn.projections_dirty) {
                    this.refresh_projections(window, cx);
                }
            });
        })
        .detach();
    }

    /// Stop the running turn through the Host cancel endpoint.
    pub(super) fn cancel_turn(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.turn.session.clone() else {
            return;
        };
        if !self.turn.wait_for_end {
            return;
        }
        let (method, args) = if self.subagents.address_of(&session_id).is_some() {
            (
                "subagents/interruptByUser",
                json!({ "childSessionId": session_id }),
            )
        } else {
            (
                "session/cancel",
                json!({ "request": { "sessionId": session_id } }),
            )
        };
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::unary::<Value>(method, args).await;
            if let Err(error) = result {
                let _ = this.update_in(cx, |this, window, cx| this.turn_failed(error, window, cx));
            }
        })
        .detach();
    }

    /// Adopt conversation-facing General settings and re-derive the transcript.
    pub(super) fn turn_settings_changed(&mut self) {
        use dsh_client_ui_settings_general::units::u158b::general_controls::{
            CollapseTiming, FoldedReplies, PerformanceUsageMode,
        };
        let general = &self.settings.general;
        let prefs = chat::ChatPrefs {
            detail: general.transcript_view,
            collapse_on_next_input: general.collapse_timing == CollapseTiming::NextInput,
            final_reply_only: general.folded_replies == FoldedReplies::Final,
            font_size: general.text_font_size as f32,
            compact_usage: general.performance_usage == PerformanceUsageMode::Compact,
        };
        if self.turn.prefs != prefs {
            if self.turn.prefs.compact_usage != prefs.compact_usage {
                self.turn.composer_stat = None;
            }
            self.turn.prefs = prefs;
            self.turn.sync_lines();
        }
    }

    pub(super) fn set_composer_stat(
        &mut self,
        stat: Option<ComposerStat>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.turn.composer_stat = stat;
        self.sync_composer(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_turn(&mut self, key: String, cx: &mut Context<Self>) {
        if !self.turn.expanded.remove(&key) {
            self.turn.expanded.insert(key);
        }
        self.turn.sync_lines();
        cx.notify();
    }

    /// Close the open turn usage dialog; whether one was open.
    pub(super) fn dismiss_turn_usage(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self
            .turn
            .expanded
            .iter()
            .find(|key| key.ends_with(chat::USAGE_KEY_SUFFIX))
            .cloned();
        let Some(key) = open else { return false };
        self.toggle_turn(key, cx);
        true
    }

    pub(super) fn set_feedback(&mut self, key: String, positive: bool, cx: &mut Context<Self>) {
        if self.turn.feedback.get(&key) == Some(&positive) {
            self.turn.feedback.remove(&key);
        } else {
            self.turn.feedback.insert(key, positive);
        }
        self.turn.sync_lines();
        cx.notify();
    }

    /// Branch into a new Session at the reply's durable sequence and open it.
    pub(super) fn fork_session(
        &mut self,
        at_seq: Option<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session_id) = self.turn.session.clone() else {
            return;
        };
        self.fork_session_id(session_id, at_seq, window, cx);
    }

    /// Fork any listed session, optionally at a sequence, and open the fork.
    pub(super) fn fork_session_id(
        &mut self,
        session_id: String,
        at_seq: Option<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.turn.locked() {
            return;
        }
        let mut request = json!({ "sessionId": session_id });
        if let Some(seq) = at_seq {
            request["atSeq"] = json!(seq);
        }
        cx.spawn_in(window, async move |this, cx| {
            let result =
                transport::unary::<CreatedSession>("session/fork", json!({ "request": request }))
                    .await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(forked) => {
                    this.open_session(Some(&forked.session_id), window, cx);
                    this.refresh_sessions(window, cx);
                }
                Err(error) => this.turn_failed(error, window, cx),
            });
        })
        .detach();
    }

    fn session_title(&self) -> SharedString {
        let Some(id) = self.turn.session.as_deref() else {
            return SharedString::default();
        };
        self.sessions
            .title_of(id)
            .or_else(|| self.subagents.title_of(id))
            .or_else(|| {
                self.sessions
                    .cwd_of(id)
                    .map(|cwd| workspace_title_of(&cwd))
                    .filter(|title| !title.is_empty())
                    .map(Into::into)
            })
            .unwrap_or_else(|| id.to_owned().into())
    }

    fn preset_label(&self, _cx: &App) -> SharedString {
        let projections = self.turn.projections.borrow();
        let preset = projections
            .agent_preset
            .as_deref()
            .or((!self.presets.current.is_empty()).then_some(self.presets.current.as_str()));
        dsh_client_ui_agent_preset::units::u154a::model::header_label(
            preset,
            &self.presets.options,
            &dsh_client_ui_agent_preset::units::u154a::AgentPresetCopy::new(
                dsh_ui_prelude::Locale::En,
            ),
        )
        .map(|(label, _)| label.into())
        .unwrap_or_default()
    }

    /// Load the host model catalog used by the model picker.
    /// Choose the session's model through `session/selectModel`, creating the
    /// session first on the New Session screen.
    pub(super) fn select_model(
        &mut self,
        provider: String,
        model: String,
        effort: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session_id) = self.turn.session.clone() else {
            self.turn.pending_model = Some((provider, model, effort));
            self.ensure_composer_session(window, cx);
            return;
        };
        self.turn.selecting_model += 1;
        cx.spawn_in(window, async move |this, cx| {
            let mut request =
                json!({ "sessionId": &session_id, "provider": provider, "model": model });
            if let Some(effort) = effort {
                request["reasoningEffort"] = json!(effort);
            }
            let result =
                transport::unary::<Value>("session/selectModel", json!({ "request": request }))
                    .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.turn.session.as_ref() != Some(&session_id) {
                    return;
                }
                this.turn.selecting_model = this.turn.selecting_model.saturating_sub(1);
                match result {
                    Ok(_) => {
                        this.refresh_projections(window, cx);
                        if this.turn.snapshot_ready {
                            this.send_prompt(window, cx);
                        }
                    }
                    Err(error) => this.turn_failed(error, window, cx),
                }
                this.sync_composer(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn conversation(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let panel = self.session_panel_frame(window);
        let jobs_visible = self.trajectory.is_none()
            && (panel.is_some()
                || self.header_menu == Some(super::header_menus::HeaderMenu::Panel));
        self.sync_jobs(jobs_visible, window, cx);
        self.sync_subagents(cx);
        self.settle_transcript(window);
        let environment_overlay = self.environment_overlay(window, cx);
        let (inset, opacity) = panel.map_or((0.0, 0.0), |(inset, _, opacity)| (inset, opacity));
        crate::diagnostics::set_session_panel_frame(inset, opacity);
        let rail = self
            .trajectory
            .is_none()
            .then(|| self.turn_rail(self.column_width(window) - inset, window, cx))
            .flatten();
        let column = self.column_width(window);
        let width = self.card_width(window) + 2.0 * cm::SIDE_CLEARANCE;
        let content_width = self.content_width(window);
        let to_bottom = self.to_bottom_button(content_width, column - inset, cx);
        let scrollbar = self
            .trajectory
            .is_none()
            .then(|| self.transcript_scrollbar(cx));
        let crumbs = self.subagent_crumbs(cx);
        let theme = cx.theme();
        let p = theme.palette;
        crate::diagnostics::set_card_count("dockedEnvironment", usize::from(panel.is_some()));
        crate::diagnostics::set_assistant_bytes(
            self.turn
                .lines
                .borrow()
                .iter()
                .map(ChatLine::assistant_bytes)
                .sum(),
        );
        let lines = self.turn.lines.clone();
        let selection = self.turn.selection.clone();
        let font_size = self.turn.prefs.font_size;
        let session = self.turn.session.clone();
        if !self.embedded() {
            super::plugin_bridge::set_session(session.as_deref());
        }
        let hero = cx.weak_entity();
        let title = self.session_title();
        let preset = self.preset_label(cx);
        let floating = self.trajectory.is_some();
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .when(self.embedded() || !super::uses_shell_background(cx), |body| {
                body.bg(p.alias_bg_base)
            })
            .font_family(theme.typography.text_family.clone())
            .text_color(p.alias_label_primary)
            .children((!self.embedded()).then(|| chat::header(
                title,
                crumbs,
                self.subagents_running(),
                preset,
                self.panels.is_open(),
                column,
                self.trajectory.is_some(),
                self.plugin_view.clone(),
                if self.session_panel_layout(window, true).is_some() {
                    self.session_panel_pinned
                } else {
                    self.header_menu == Some(super::header_menus::HeaderMenu::Panel)
                },
                self.drawer(),
                self.drawer() && crate::platform::darwin_frame() && !window.is_fullscreen(),
                hero.clone(),
                cx,
            )))
            .children(self.trajectory_view())
            .when_some(self.plugin_view.clone().filter(|_| self.trajectory.is_none()), |body, id| {
                body.child(
                    div().flex_1().min_h_0().w_full().child(super::plugin_bridge::surface(
                        format!("view-{id}"),
                        serde_json::json!({ "kind": "slot", "slot": "conversation.view", "only": id }).to_string(),
                    )),
                )
            })
            .when(self.trajectory.is_none() && self.plugin_view.is_none(), |conversation| {
                conversation.child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .pr(px(inset))
                        .on_scroll_wheel(cx.listener(
                            |hero, event: &gpui::ScrollWheelEvent, window, cx| {
                                let delta = event.delta.pixel_delta(window.line_height()).y;
                                super::wheel::reached_transcript();
                                hero.transcript_wheeled(delta, window, cx);
                            },
                        ))
                        .child(self.selection_layer(cx))
                        .child(
                            list(self.turn.list.clone(), move |ix, window, cx| {
                                let lines = lines.borrow();
                                let Some(line) = lines.get(ix) else {
                                    return div().into_any_element();
                                };
                                let row = chat::render_line(
                                    line,
                                    ix == 0,
                                    ix + 1 == lines.len(),
                                    window.viewport_size().height,
                                    content_width,
                                    column - inset,
                                    font_size,
                                    session.as_deref(),
                                    hero.clone(),
                                    cx,
                                );
                                gpui::selectable_row(&selection, ix, row).into_any_element()
                            })
                            .flex_1()
                            .min_h_0()
                            .w_full(),
                        )
                        .children(rail)
                        .children(to_bottom)
                        .when_some(panel, |body, (_, width, opacity)| {
                            body.child(self.docked_environment(width, opacity, cx))
                        })
                        .children(environment_overlay),
                )
            })
            .child(
                div()
                    .w_full()
                    .pr(px(SCROLL_GUTTER + inset))
                    .when(floating, |seat| {
                        // The ledger runs under the composer and fades out.
                        seat.absolute()
                            .bottom_0()
                            .left_0()
                            .child(seat_fade(p.alias_bg_base))
                            .child(measure_seat(cx.weak_entity()))
                    })
                    .child(
                    div()
                        .w_full()
                        .max_w(px(width))
                        .mx_auto()
                        .pb(px(0.0))
                        .map(|seat| match self.takeover(window, cx) {
                            // The oracle takeover occupies the composer seat.
                            Some(card) => seat.child(card),
                            None if self.subagent_read_only().is_some() => {
                                seat.children(self.subagent_read_only())
                            }
                            None => seat
                                .children(self.composer_dock(window, cx))
                                .child(self.file_target()),
                        })
                ),
            )
            .children(scrollbar)
    }
}

/// The oracle scroll body reserves its 2 px margin and 5 px stable scrollbar
/// gutter beside the transcript and the composer seat.
pub(super) const SCROLL_GUTTER: f32 = 7.0;

/// Height of the band over which content fades out under the composer.
const SEAT_FADE: f32 = 36.0;

/// Background of a composer seat that floats over its view.
fn seat_fade(base: gpui::Rgba) -> impl IntoElement {
    div()
        .absolute()
        .size_full()
        .top_0()
        .left_0()
        .flex()
        .flex_col()
        .child(div().flex_none().w_full().h(px(SEAT_FADE)).bg(
            gpui::linear_gradient(
                180.0,
                gpui::linear_color_stop(gpui::Rgba { a: 0.0, ..base }, 0.0),
                gpui::linear_color_stop(base, 1.0),
            ),
        ))
        .child(div().flex_1().w_full().bg(base))
}

/// Reports the seat's height so that the view below can scroll clear of it.
fn measure_seat(hero: gpui::WeakEntity<Hero>) -> impl IntoElement {
    gpui::canvas(
        move |bounds, window, cx| {
            let height = f32::from(bounds.size.height);
            window.defer(cx, move |_, cx| {
                let _ = hero.update(cx, |hero, cx| hero.set_trajectory_clearance(height, cx));
            });
        },
        |_, (), _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Sample the browser zone for one outbound prompt, as the oracle's
/// `Intl.DateTimeFormat().resolvedOptions().timeZone` does.
fn resolved_client_time_zone() -> Option<String> {
    Some(crate::platform::system_zone_name()).filter(|zone| !zone.is_empty())
}

/// Toast text of a prompt that never reached the Host: the browser's fetch failure.
fn prompt_transport_text(error: &str) -> String {
    let reason = error
        .split_once("TypeError: ")
        .map_or(error, |(_, rest)| rest.lines().next().unwrap_or(rest));
    format!("client api: session/prompt failed: {reason} (gateway/internal)")
}

const COMPOSER_LEFT: &str = "composer-input-left";
const COMPOSER_RIGHT: &str = "composer-input-right";
const COMPOSER_ACTIVITY: &str = "composer-input-activity";
pub(super) const COMPOSER_DOCK: &str = "composer-input-dock";
/// Surfaces of the composer seats, whose plugins may restyle the composer text.
const COMPOSER_SEATS: [&str; 4] = [COMPOSER_LEFT, COMPOSER_RIGHT, COMPOSER_ACTIVITY, COMPOSER_DOCK];

/// The third-party entries of composer tool-row `slot`, in a seat as large as
/// they measure; `None` while no plugin registers there.
fn composer_row_seat(
    id: &'static str,
    slot: &str,
    owner: Value,
    handler: Option<super::plugin_bridge::CallbackHandler>,
) -> Option<gpui::AnyElement> {
    if !super::plugin_bridge::has_slot(slot) {
        return None;
    }
    // A tool-row seat is a standard-control-sized box until its intrinsic
    // measurement arrives; a 1px seed would circularly measure its own clip.
    let (width, height) = super::plugin_bridge::measure(id).unwrap_or((28.0, 28.0));
    let content = json!({ "kind": "slot", "slot": slot, "owner": owner }).to_string();
    let seat = div().flex_none().w(px(width.max(1.0))).h(px(height.max(1.0)));
    Some(match handler {
        Some(handler) => seat
            .child(super::plugin_bridge::surface_with_callbacks(id.to_owned(), content, handler))
            .into_any_element(),
        None => seat
            .child(super::plugin_bridge::surface(id.to_owned(), content))
            .into_any_element(),
    })
}
