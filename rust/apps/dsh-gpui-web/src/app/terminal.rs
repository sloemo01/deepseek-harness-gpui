//! One sidebar terminal: shell start-up, the attached output stream, numbered
//! input and the emulated screen. Port of the oracle `TerminalView` model and
//! `TerminalBody` screen.
//!
//! Closing a tab ends its process. Dropping the pane only detaches, and the
//! Host keeps the process for its own retention period.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use dsh_api_terminal_controller::units::u004b::types::{
    RemoteUplinkWindow, TerminalCell, TerminalCellColor, TerminalEnvironment, TerminalFrame,
    TerminalInput, TerminalParty, TerminalProcessState, TerminalRow, TerminalSandboxMode,
    TerminalHandBackOutcome, TerminalShell, WebTerminalInfo,
};
use dsh_client_ui_primitives::units::u131a::render::{ModalProps, ModalTone, modal};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_client_ui_primitives::units::u146c::atoms::{
    ButtonSize, ButtonVariant, TagTone, button, tag,
};
use dsh_client_ui_primitives::units::u146c::text_input::{TextInput, TextInputEvent};
use dsh_client_ui_sidebar_terminal::units::u168c::{
    TerminalCopyLineEnding, TerminalEmulator, TerminalGridPosition, TerminalIssue,
    TerminalKeyAction, TerminalKeyInput, TerminalKeyModifiers, TerminalScrollFollow,
    TerminalSelectionMode, evaluate_terminal_key, fit_grid, terminal_cell_in_selection,
    terminal_cursor_colors, terminal_line_selection, terminal_paste_data, terminal_row_styled_text,
    terminal_row_window, rename_commit, terminal_selection_text, terminal_word_selection,
};
use dsh_client_ui_sidebar_terminal::units::u168c::locales::input_interrupted;
use dsh_ui_prelude::{
    ActiveTheme, Localize, components::scroll_area, icon, metrics::radius, theme::Elevation,
};
use gpui::{
    AnyElement, App, AsyncApp, Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler,
    EventEmitter, FocusHandle, Focusable, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, Pixels, Point, Render, Rgba, ScrollHandle, ScrollWheelEvent,
    SharedString, Styled, Task, UTF16Selection, WeakEntity, Entity, Subscription, Window, div, font, point, prelude::*,
    px, size,
};
use serde_json::json;

use crate::transport::{self, Mux};
use super::shared_preferences;

pub(super) const NS: &str = "sidebarTerminal";
/// Oracle `.screen` padding.
const PADDING: f32 = 8.0;
/// Width the oracle's fit reserves for the scrollbar.
const SCROLLBAR: f32 = 14.0;
const OVERSCAN: usize = 4;
const BLINK: Duration = Duration::from_millis(500);
/// Pause before replacing a lost connection.
const RECONNECT: Duration = Duration::from_millis(1000);

thread_local! {
    /// Configured terminal font family (empty: the code font) and size.
    static FONT: RefCell<(String, f32)> = const { RefCell::new((String::new(), 13.0)) };
}

pub(super) fn set_font(family: String, size: f32) {
    FONT.set((family, size));
}

pub(super) fn preferred_shell() -> Option<String> {
    shared_preferences::get(shared_preferences::TERMINAL_SHELL)
}

pub(super) fn remember_shell(path: &str) {
    shared_preferences::set(shared_preferences::TERMINAL_SHELL, path.to_owned());
}

pub(super) async fn shells(session: &str) -> Result<Vec<TerminalShell>, String> {
    transport::unary("terminal/shells", json!({"agentId": session})).await
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Loading,
    Creating,
    Connecting,
    Connected,
    Disconnected,
    Closed,
    Failed,
}

/// Commands of one attachment, numbered from one and bounded by the Host's
/// input and carrier budgets until acknowledged.
#[derive(Default)]
struct Uplink {
    sequence: u64,
    pending: BTreeMap<u64, (usize, usize)>,
    queued: VecDeque<(TerminalInput, usize, usize)>,
    window: Option<RemoteUplinkWindow>,
    bytes: usize,
    buffered: usize,
    in_flight: usize,
}

impl Uplink {
    /// Queue one command of `bytes` raw input, or report that a budget is full.
    fn queue(
        &mut self,
        command: impl FnOnce(u64) -> TerminalInput,
        bytes: usize,
        environment: &TerminalEnvironment,
    ) -> bool {
        let command = command(self.sequence + 1);
        let encoded = serde_json::to_vec(&command).map_or(usize::MAX, |bytes| bytes.len());
        let frame = encoded.saturating_add(
            self.window
                .map_or(0, |window| window.frame_overhead_bytes),
        );
        if self.bytes + bytes > environment.max_input_bytes
            || self.buffered.saturating_add(frame) > environment.max_buffered_bytes
            || self.window.is_some_and(|window| frame > window.max_bytes)
        {
            return false;
        }
        self.sequence += 1;
        self.bytes += bytes;
        self.buffered += frame;
        self.queued.push_back((command, bytes, frame));
        true
    }

    fn flush(&mut self, mux: &Mux) -> Result<(), String> {
        while let Some((command, bytes, frame)) = self.queued.front() {
            if self
                .window
                .is_some_and(|window| self.in_flight + frame > window.max_bytes)
            {
                break;
            }
            mux.send(serde_json::to_value(command).map_err(|error| error.to_string())?)?;
            self.pending.insert(command.sequence(), (*bytes, *frame));
            self.in_flight += frame;
            self.queued.pop_front();
        }
        Ok(())
    }

    fn acknowledge(&mut self, sequence: u64) -> bool {
        let Some((bytes, frame)) = self.pending.remove(&sequence) else {
            return false;
        };
        self.bytes -= bytes;
        self.buffered -= frame;
        self.in_flight -= frame;
        true
    }
}

/// Requests a pane makes of the tab that holds it.
pub(super) enum PaneEvent {
    /// Replace this tab with a fresh terminal.
    New,
}

/// Measured character grid of the last painted frame.
#[derive(Clone, Copy, Default)]
struct Grid {
    origin: Point<Pixels>,
    cell: f32,
    line: f32,
}

fn returnable(phase: Phase, info: Option<&WebTerminalInfo>) -> bool {
    phase == Phase::Connected && info.is_some_and(|info| {
        info.state == TerminalProcessState::Running
            && info.origin == TerminalParty::Agent
            && info.control == TerminalParty::User
            && info.agent_released != Some(true)
    })
}

/// A confirmation only authorizes the currently displayed takeover. A state
/// change or detach invalidates late responses, even across a fast reconnect.
#[derive(Default)]
struct HandBack {
    generation: u64,
    pending: bool,
    confirming: bool,
    failure: Option<String>,
}

impl HandBack {
    fn clear(&mut self) {
        *self = Self { generation: self.generation + 1, ..Self::default() };
    }

    fn begin(&mut self, confirmed: bool) -> Option<u64> {
        if self.pending || confirmed != self.confirming {
            return None;
        }
        self.clear();
        self.pending = true;
        Some(self.generation)
    }

    fn finish(&mut self, generation: u64, result: Result<TerminalHandBackOutcome, String>) {
        if !self.pending || generation != self.generation {
            return;
        }
        self.pending = false;
        match result {
            Ok(TerminalHandBackOutcome::NeedsConfirmation) => self.confirming = true,
            Ok(_) => (), // The attachment publishes the new owner, not the response.
            Err(error) => self.failure = Some(error),
        }
    }
}

pub(super) struct TerminalPane {
    session: String,
    id: String,
    shell_path: Option<String>,
    /// Attach to an existing Host terminal instead of starting a shell.
    adopt: bool,
    phase: Phase,
    issue: Option<TerminalIssue>,
    error: Option<String>,
    input_interrupted: bool,
    environment: Option<TerminalEnvironment>,
    info: Option<WebTerminalInfo>,
    writable: bool,
    emulator: TerminalEmulator,
    output: u64,
    uplink: Uplink,
    /// Replaced by each connection so a superseded stream's callbacks are ignored.
    connection: u64,
    attachment: Option<Mux>,
    retention: Option<Mux>,
    /// Retained across the pane's life so a created process is always closed.
    closing: bool,
    focus: FocusHandle,
    /// Focus the screen on its next frame, once it accepts input.
    take_focus: bool,
    /// Control was tapped and holds for the next key.
    control_armed: bool,
    scroll: ScrollHandle,
    follow: TerminalScrollFollow,
    grid: Grid,
    /// Columns and rows already requested from the Host.
    requested: Option<(usize, usize)>,
    selection: Option<(TerminalGridPosition, TerminalGridPosition, TerminalSelectionMode)>,
    selecting: bool,
    composing: String,
    wheel: f32,
    cursor_on: bool,
    blink: Option<Task<()>>,
    rename: Option<Rename>,
    hand_back: HandBack,
    cancel_focus: FocusHandle,
}

/// The tab title being edited in place.
struct Rename {
    input: Entity<TextInput>,
    _events: Subscription,
}

impl EventEmitter<PaneEvent> for TerminalPane {}

impl Focusable for TerminalPane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TerminalPane {
    /// Start a shell in `session`, or the remembered one when `shell_path` is absent.
    pub(super) fn start(
        session: String,
        shell_path: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut pane = Self::new(session, uuid::Uuid::new_v4().to_string(), cx);
        pane.shell_path = shell_path;
        pane.refresh(cx);
        pane
    }

    /// Attach to a terminal the Host already runs.
    pub(super) fn attach(session: String, info: WebTerminalInfo, cx: &mut Context<Self>) -> Self {
        let mut pane = Self::new(session, info.id.clone(), cx);
        pane.adopt = true;
        pane.info = Some(info);
        pane.refresh(cx);
        pane
    }

    fn new(session: String, id: String, cx: &mut Context<Self>) -> Self {
        Self {
            session,
            id,
            shell_path: None,
            adopt: false,
            phase: Phase::Loading,
            issue: None,
            error: None,
            input_interrupted: false,
            environment: None,
            info: None,
            writable: false,
            emulator: TerminalEmulator::new(80, 24, 0),
            output: 0,
            uplink: Uplink::default(),
            connection: 0,
            attachment: None,
            retention: None,
            closing: false,
            focus: cx.focus_handle().tab_stop(true),
            take_focus: true,
            control_armed: false,
            scroll: ScrollHandle::new(),
            follow: TerminalScrollFollow::default(),
            grid: Grid::default(),
            requested: None,
            selection: None,
            selecting: false,
            composing: String::new(),
            wheel: 0.0,
            cursor_on: true,
            blink: None,
            rename: None,
            hand_back: HandBack::default(),
            cancel_focus: cx.focus_handle().tab_stop(true),
        }
    }

    pub(super) fn terminal_id(&self) -> &str {
        &self.id
    }

    pub(super) fn title(&self) -> Option<SharedString> {
        self.info.as_ref().map(|info| info.title.clone().into())
    }

    pub(super) fn agent_controlled(&self) -> bool {
        self.info.as_ref().is_some_and(|info| {
            info.origin == TerminalParty::Agent && info.control == TerminalParty::Agent
        })
    }

    /// Tab badge: who controls an agent's terminal, else the sandbox it runs in.
    pub(super) fn badge(&self, cx: &App) -> Option<AnyElement> {
        let info = self.info.as_ref()?;
        if info.origin != TerminalParty::Agent {
            return None;
        }
        let explanation = badge_explanation(info, |key| cx.t(NS, key).to_string())?;
        let mark = if info.control == TerminalParty::Agent {
            tag(TagTone::Info, cx.t(NS, "badge.agent"), cx)
        } else {
            tag(TagTone::Neutral, cx.t(NS, "badge.sandbox"), cx)
        };
        let id = SharedString::from(format!("terminal-badge-{}", self.id));
        Some(
            div()
                .relative()
                .flex()
                .flex_none()
                .child(mark)
                .child(hint(id, explanation, Side::Bottom).delay(500).max_width(320.0))
                .into_any_element(),
        )
    }

    /// Focus this terminal when its tab is next drawn.
    pub(super) fn request_focus(&mut self) {
        self.take_focus = true;
    }

    /// Whether keys go to this terminal's program or its title editor.
    pub(super) fn takes_keys(&self, window: &Window) -> bool {
        self.rename.is_some() || self.focus.is_focused(window)
    }

    fn fail(&mut self, error: String, cx: &mut Context<Self>) {
        self.issue = if error.contains("terminal limit") {
            Some(TerminalIssue::TerminalLimit)
        } else {
            None
        };
        self.error = Some(error);
        self.phase = Phase::Failed;
        self.writable = false;
        cx.notify();
    }

    fn fail_issue(&mut self, issue: TerminalIssue, cx: &mut Context<Self>) {
        self.detach();
        self.issue = Some(issue);
        self.phase = Phase::Failed;
        self.writable = false;
        cx.notify();
    }

    fn detach(&mut self) {
        self.hand_back.clear();
        self.connection += 1;
        self.attachment = None;
        self.uplink = Uplink::default();
        self.requested = None;
    }

    /// Discover the environment, then create or find the process and attach.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.detach();
        self.phase = Phase::Loading;
        self.error = None;
        self.issue = None;
        cx.notify();
        let session = self.session.clone();
        cx.spawn(async move |pane, cx| {
            if let Err(error) = Self::start_process(&pane, &session, cx).await {
                let _ = pane.update(cx, |pane, cx| pane.fail(error, cx));
            }
        })
        .detach();
    }

    async fn start_process(
        pane: &WeakEntity<Self>,
        session: &str,
        cx: &mut AsyncApp,
    ) -> Result<(), String> {
        let gone = |_| "terminal closed".to_owned();
        let args = json!({"agentId": session});
        let environment: TerminalEnvironment =
            transport::unary("terminal/environment", args).await?;
        let (id, adopt, chosen) = pane
            .update(cx, |pane, _| {
                pane.environment = Some(environment.clone());
                (pane.id.clone(), pane.adopt, pane.shell_path.clone())
            })
            .map_err(gone)?;
        let info = if adopt {
            let listed: Vec<WebTerminalInfo> =
                transport::unary("terminal/list", json!({"sessionId": session})).await?;
            let Some(info) = listed.into_iter().find(|info| info.id == id) else {
                pane.update(cx, |pane, cx| {
                    pane.fail_issue(TerminalIssue::MissingTerminal, cx)
                })
                .map_err(gone)?;
                return Ok(());
            };
            info
        } else {
            let path = match chosen {
                Some(path) => Some(path),
                None => {
                    let shells = shells(session).await?;
                    let preferred = preferred_shell();
                    shells
                        .iter()
                        .find(|shell| Some(&shell.path) == preferred.as_ref())
                        .or_else(|| shells.first())
                        .map(|shell| shell.path.clone())
                }
            };
            if let Some(path) = &path {
                remember_shell(path);
            }
            pane.update(cx, |pane, cx| {
                pane.phase = Phase::Creating;
                cx.notify();
            })
            .map_err(gone)?;
            let mut request = json!({
                "id": id,
                "cols": 80.min(environment.max_cols),
                "rows": 24.min(environment.max_rows),
            });
            if let Some(path) = path {
                request["shellPath"] = json!(path);
            }
            transport::unary(
                "terminal/create",
                json!({"agentId": session, "request": request}),
            )
            .await?
        };
        let closed = pane
            .update(cx, |pane, cx| {
                if pane.closing {
                    return true;
                }
                pane.adopt = true;
                pane.info = Some(info);
                pane.retain(cx);
                false
            })
            .unwrap_or(true);
        if closed && !adopt {
            // The tab closed while its shell was starting.
            transport::call(
                "terminal/close",
                json!({"agentId": session, "id": id}),
            )
            .await?;
        }
        Ok(())
    }

    /// Hold the Host process for this window, then attach to its screen.
    fn retain(&mut self, cx: &mut Context<Self>) {
        self.detach();
        self.phase = Phase::Connecting;
        self.error = None;
        self.issue = None;
        cx.notify();
        let connection = self.connection;
        let owner = cx.weak_entity();
        let failed = owner.clone();
        let items = cx.to_async();
        let errors = items.clone();
        let mux = Mux::open(
            &[(
                "terminal/retain",
                json!({"sessionId": self.session, "id": self.id}),
            )],
            move |_, _| {
                let _ = owner.update(&mut items.clone(), |pane, cx| {
                    if pane.connection == connection {
                        pane.connect(cx);
                    }
                });
            },
            move |error| {
                let _ = failed.update(&mut errors.clone(), |pane, cx| {
                    if pane.connection == connection {
                        pane.lost(error, cx);
                    }
                });
            },
        );
        match mux {
            Ok(mux) => self.retention = Some(mux),
            Err(error) => self.fail(error, cx),
        }
    }

    /// Open a fresh attachment. Its first frame is the whole screen, and input
    /// left over from an earlier attachment is never replayed.
    fn connect(&mut self, cx: &mut Context<Self>) {
        self.detach();
        self.phase = Phase::Connecting;
        self.writable = false;
        cx.notify();
        let connection = self.connection;
        let owner = cx.weak_entity();
        let failed = owner.clone();
        let ended = owner.clone();
        let items = cx.to_async();
        let errors = items.clone();
        let ends = items.clone();
        let mux = Mux::open_finite(
            "terminal/attach",
            json!({"agentId": self.session, "id": self.id}),
            move |value| {
                let frame = serde_json::from_value::<TerminalFrame>(value);
                let _ = owner.update(&mut items.clone(), |pane, cx| {
                    if pane.connection != connection {
                        return;
                    }
                    match frame {
                        Ok(frame) => pane.receive(frame, cx),
                        Err(_) => pane.fail_issue(TerminalIssue::InvalidOutput, cx),
                    }
                });
            },
            move |error| {
                let _ = failed.update(&mut errors.clone(), |pane, cx| {
                    if pane.connection == connection {
                        pane.lost(error, cx);
                    }
                });
            },
            move || {
                let _ = ended.update(&mut ends.clone(), |pane, cx| {
                    if pane.connection == connection {
                        pane.ended(cx);
                    }
                });
            },
        );
        match mux {
            Ok(mux) => self.attachment = Some(mux),
            Err(error) => self.fail(error, cx),
        }
    }

    fn exited(&self) -> bool {
        self.info
            .as_ref()
            .is_some_and(|info| info.state == TerminalProcessState::Exited)
    }

    fn ended(&mut self, cx: &mut Context<Self>) {
        if self.exited() {
            self.detach();
            self.phase = Phase::Closed;
            self.writable = false;
            cx.notify();
        } else {
            self.fail_issue(TerminalIssue::AttachmentEnded, cx);
        }
    }

    /// A stream failed: retry a dropped connection, report anything else.
    fn lost(&mut self, error: String, cx: &mut Context<Self>) {
        if self.exited() {
            return self.ended(cx);
        }
        self.detach();
        if !error.starts_with("Host event connection closed") {
            return self.fail(error, cx);
        }
        self.phase = Phase::Disconnected;
        self.writable = false;
        cx.notify();
        let connection = self.connection;
        cx.spawn(async move |pane, cx| {
            cx.background_executor().timer(RECONNECT).await;
            let _ = pane.update(cx, |pane, cx| {
                if pane.connection == connection && !pane.closing {
                    pane.retain(cx);
                }
            });
        })
        .detach();
    }

    fn receive(&mut self, frame: TerminalFrame, cx: &mut Context<Self>) {
        match frame {
            TerminalFrame::Snapshot {
                sequence,
                screen,
                info,
                writable,
                input_window,
                ..
            } => {
                let scrollback = self
                    .environment
                    .as_ref()
                    .map_or(0, |environment| environment.scrollback);
                self.emulator = TerminalEmulator::new(info.cols, info.rows, scrollback);
                self.emulator.process(screen.as_bytes());
                self.output = sequence;
                self.uplink.window = input_window;
                self.selection = None;
                self.scroll_to_end();
                self.adopt_info(info, writable);
            }
            TerminalFrame::Output { sequence, data } => {
                if sequence != self.output + 1 {
                    return self.fail_issue(TerminalIssue::InvalidOutput, cx);
                }
                self.output = sequence;
                let before = self.emulator.scrollback_len();
                self.emulator.process(data.as_bytes());
                // Rows a full scrollback drops would shift a selection onto other text.
                if self.emulator.scrollback_len() == before && before > 0 {
                    self.selection = None;
                }
            }
            TerminalFrame::State { info, writable } => {
                if self.emulator.size() != (info.cols, info.rows) {
                    self.emulator.resize(info.cols, info.rows);
                }
                self.adopt_info(info, writable);
            }
            TerminalFrame::Ack { sequence, refusal, input_issue } => {
                if !self.uplink.acknowledge(sequence) {
                    return self.fail_issue(TerminalIssue::InvalidOutput, cx);
                }
                self.input_interrupted |= input_issue.is_some();
                if refusal.is_some() {
                    self.writable = false;
                } else {
                    self.flush(cx);
                }
            }
        }
        cx.notify();
    }

    fn adopt_info(&mut self, info: WebTerminalInfo, writable: bool) {
        self.phase = Phase::Connected;
        let writable = writable && info.state == TerminalProcessState::Running;
        self.take_focus |= writable && !self.writable;
        self.writable = writable;
        self.info = Some(info);
        if !returnable(self.phase, self.info.as_ref()) {
            self.take_focus |= self.hand_back.confirming;
            self.hand_back.clear();
        }
    }

    fn flush(&mut self, cx: &mut Context<Self>) {
        let Some(mux) = &self.attachment else {
            return;
        };
        if let Err(error) = self.uplink.flush(mux) {
            self.fail(error, cx);
            self.detach();
        }
    }

    fn write(&mut self, data: &str, typed: bool, cx: &mut Context<Self>) {
        let Some(environment) = &self.environment else {
            return;
        };
        if data.is_empty() || !self.writable || self.attachment.is_none() {
            return;
        }
        let queued = self.uplink.queue(
            |sequence| TerminalInput::Write {
                sequence,
                data: data.to_owned(),
                typed: typed.then_some(true),
            },
            data.len(),
            environment,
        );
        if !queued {
            return self.fail_issue(TerminalIssue::InputFull, cx);
        }
        self.flush(cx);
        if typed {
            self.selection = None;
            self.scroll_to_end();
            self.show_cursor(cx);
        }
        cx.notify();
    }

    /// Ask the Host for the grid that fits `available`, once per size.
    fn fit(&mut self, available: gpui::Size<Pixels>, cell: f32, line: f32, cx: &mut Context<Self>) {
        let Some(environment) = &self.environment else {
            return;
        };
        if !self.writable {
            return;
        }
        let limit = |value: usize| u16::try_from(value).unwrap_or(u16::MAX);
        let Some((cols, rows)) = fit_grid(
            f32::from(available.width) - SCROLLBAR,
            f32::from(available.height),
            cell,
            line,
            limit(environment.max_cols),
            limit(environment.max_rows),
        ) else {
            return;
        };
        let wanted = (usize::from(cols), usize::from(rows));
        if self.requested == Some(wanted) || self.emulator.size() == wanted {
            return;
        }
        if !self.uplink.queue(
            |sequence| TerminalInput::Resize {
                sequence,
                cols: wanted.0,
                rows: wanted.1,
            },
            0,
            environment,
        ) {
            return self.fail_issue(TerminalIssue::InputFull, cx);
        }
        self.requested = Some(wanted);
        self.emulator.resize(wanted.0, wanted.1);
        self.selection = None;
        self.flush(cx);
        cx.notify();
    }

    /// End the Host process; the tab is already gone.
    pub(super) fn close(&mut self, cx: &mut Context<Self>) {
        self.closing = true;
        self.detach();
        self.retention = None;
        if !self.adopt && self.info.is_none() {
            // `start_process` closes a shell still being created.
            return;
        }
        let args = json!({"agentId": self.session, "id": self.id});
        cx.spawn(async move |_, _| {
            if let Err(error) = transport::call("terminal/close", args).await {
                log::warn!("{error}");
            }
        })
        .detach();
    }

    /// Edit the tab title in place.
    pub(super) fn begin_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(info) = &self.info else {
            return;
        };
        let input = cx.new(|cx| {
            let mut input = TextInput::new(&info.title, 13.0, window, cx);
            input.draft.select_all();
            input
        });
        // The double-click's first click asked for the screen's focus.
        self.take_focus = false;
        input.read(cx).focus.focus(window);
        let events = cx.subscribe(&input, |pane, _, event, cx| match event {
            TextInputEvent::Enter | TextInputEvent::Blur => pane.finish_rename(true, cx),
            TextInputEvent::Changed | TextInputEvent::Focus => {}
        });
        self.rename = Some(Rename {
            input,
            _events: events,
        });
        cx.notify();
    }

    pub(super) fn rename_input(&self) -> Option<&Entity<TextInput>> {
        self.rename.as_ref().map(|rename| &rename.input)
    }

    pub(super) fn finish_rename(&mut self, commit: bool, cx: &mut Context<Self>) {
        let (Some(rename), Some(info)) = (self.rename.take(), &mut self.info) else {
            return;
        };
        cx.notify();
        let Some(title) = rename_commit(rename.input.read(cx).value(), &info.title) else {
            return;
        };
        if !commit {
            return;
        }
        info.title.clone_from(&title);
        let args = json!({"agentId": self.session, "id": self.id, "title": title});
        cx.spawn(async move |pane, cx| {
            if let Err(error) = transport::call("terminal/rename", args).await {
                let _ = pane.update(cx, |pane, cx| {
                    pane.error = Some(error);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn show_cursor(&mut self, cx: &mut Context<Self>) {
        self.cursor_on = true;
        self.blink = Some(cx.spawn(async move |pane, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let alive = pane.update(cx, |pane, cx| {
                    pane.cursor_on = !pane.cursor_on;
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    fn copy_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((start, end, mode)) = self.selection else {
            return false;
        };
        let cols = self.emulator.size().0;
        let text = terminal_selection_text(
            &self.emulator.styled_screen(),
            cols,
            start,
            end,
            mode,
            TerminalCopyLineEnding::Unix,
        );
        if text.is_empty() {
            return false;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        true
    }

    /// Return to the live rows; the next frame follows output again.
    fn scroll_to_end(&self) {
        let end = self.scroll.max_offset().height;
        self.scroll.set_offset(point(px(0.0), -end));
    }

    fn scroll_rows(&mut self, rows: f32, cx: &mut Context<Self>) {
        let max = self.scroll.max_offset().height;
        let y = (self.scroll.offset().y - px(rows * self.grid.line)).clamp(-max, px(0.0));
        self.scroll.set_offset(point(px(0.0), y));
        cx.notify();
    }

    /// Send a key a touch keyboard lacks, as if it were pressed.
    fn press_key(&mut self, key: &str, control: bool, cx: &mut Context<Self>) {
        let action = evaluate_terminal_key(TerminalKeyInput {
            key,
            key_char: None,
            modifiers: TerminalKeyModifiers { shift: false, alt: false, control, meta: false },
            application_cursor_keys: self.emulator.application_cursor(),
            is_mac: gpui::is_macos(),
            mac_option_is_meta: false,
        });
        if let TerminalKeyAction::SendKey(data) = action {
            self.write(&data, true, cx);
        }
    }

    /// The keys a touch keyboard lacks. Control holds for the next one typed.
    fn touch_keys(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let armed = self.control_armed;
        let key = |id: &'static str, face: AnyElement, on: bool| {
            div()
                .id(id)
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .h(px(dsh_ui_prelude::touch::ROW))
                .rounded(px(radius::SM))
                .text_size(px(13.0))
                .text_color(p.alias_label_primary)
                .bg(if on { p.alias_interactive_bg_active } else { p.alias_bg_layer_2 })
                .active(move |style| style.bg(p.alias_interactive_bg_active))
                // The keyboard stays as it is through the tap.
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.keep_soft_keyboard();
                    cx.stop_propagation();
                })
                .child(face)
        };
        let word = |text: &'static str| div().child(text).into_any_element();
        let arrow = |glyph: &'static str| icon(glyph).size(14.0).color(p.alias_label_primary).into_any_element();
        let keys = [
            ("terminal-key-escape", word("esc"), "escape", false),
            ("terminal-key-tab", word("tab"), "tab", false),
            ("terminal-key-interrupt", word("^C"), "c", true),
            ("terminal-key-left", arrow("chevron-left-outline"), "left", false),
            ("terminal-key-down", arrow("chevron-down-outline"), "down", false),
            ("terminal-key-up", arrow("chevron-up-outline"), "up", false),
            ("terminal-key-right", arrow("chevron-right-outline"), "right", false),
        ];
        let control = key("terminal-key-control", word("ctrl"), armed).on_click(cx.listener(|pane, _, _, cx| {
            pane.control_armed = !pane.control_armed;
            cx.notify();
        }));
        div().flex().flex_none().gap(px(4.0)).px(px(8.0)).py(px(6.0)).child(control).children(keys.map(
            |(id, face, name, held)| {
                key(id, face, false).on_click(cx.listener(move |pane, _, _, cx| {
                    let control = held || std::mem::take(&mut pane.control_armed);
                    pane.press_key(name, control, cx);
                    cx.notify();
                }))
            },
        ))
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let held = key.modifiers;
        let mac = gpui::is_macos();
        let command = if mac {
            held.platform && !held.control
        } else {
            held.control && held.shift
        };
        if command && key.key == "v" {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                let data = terminal_paste_data(&text, self.emulator.bracketed_paste());
                self.write(&data, true, cx);
            }
            return cx.stop_propagation();
        }
        if command && key.key == "c" {
            self.copy_selection(cx);
            return cx.stop_propagation();
        }
        let action = evaluate_terminal_key(TerminalKeyInput {
            key: if key.key == "space" { " " } else { &key.key },
            key_char: key.key_char.as_deref(),
            modifiers: TerminalKeyModifiers {
                shift: held.shift,
                alt: held.alt,
                control: held.control,
                meta: held.platform,
            },
            application_cursor_keys: self.emulator.application_cursor(),
            is_mac: mac,
            mac_option_is_meta: false,
        });
        // Plain printable text is written by the input handler with the
        // characters the platform produced; a keystroke's `key_char` comes
        // from the key code and is wrong for synthesized or remapped input.
        if !held.control
            && !held.alt
            && !held.platform
            && matches!(&action, TerminalKeyAction::SendKey(data)
                if key.key_char.as_deref() == Some(data.as_str())
                    && data.chars().count() == 1
                    && !data.chars().any(char::is_control))
        {
            return;
        }
        let page = self.emulator.size().1.saturating_sub(1) as f32;
        match action {
            TerminalKeyAction::SendKey(data) => self.write(&data, true, cx),
            TerminalKeyAction::PageUp => self.scroll_rows(-page, cx),
            TerminalKeyAction::PageDown => self.scroll_rows(page, cx),
            TerminalKeyAction::SelectAll => {
                self.selection = Some((
                    TerminalGridPosition::new(0, 0),
                    TerminalGridPosition::new(
                        self.emulator.row_count().saturating_sub(1),
                        self.emulator.size().0,
                    ),
                    TerminalSelectionMode::Normal,
                ));
                cx.notify();
            }
            TerminalKeyAction::Ignored => return,
        }
        cx.stop_propagation();
    }

    /// Grid position under `pointer`, rounding to the nearer cell edge.
    fn position_at(&self, pointer: Point<Pixels>, round: bool) -> TerminalGridPosition {
        let x = f32::from(pointer.x - self.grid.origin.x) / self.grid.cell.max(1.0);
        let y = f32::from(pointer.y - self.grid.origin.y) / self.grid.line.max(1.0);
        let col = if round { x.round() } else { x.floor() };
        TerminalGridPosition::new(
            (y.max(0.0) as usize).min(self.emulator.row_count().saturating_sub(1)),
            (col.max(0.0) as usize).min(self.emulator.size().0),
        )
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window);
        let cols = self.emulator.size().0;
        self.selection = match event.click_count {
            1 => {
                let at = self.position_at(event.position, true);
                if event.modifiers.shift
                    && let Some((start, _, mode)) = self.selection
                {
                    Some((start, at, mode))
                } else {
                    let mode = if event.modifiers.alt {
                        TerminalSelectionMode::Column
                    } else {
                        TerminalSelectionMode::Normal
                    };
                    Some((at, at, mode))
                }
            }
            2 => {
                let at = self.position_at(event.position, false);
                terminal_word_selection(&self.emulator.styled_screen(), cols, at, true)
                    .map(|(start, end)| (start, end, TerminalSelectionMode::Normal))
            }
            _ => {
                let at = self.position_at(event.position, false);
                terminal_line_selection(&self.emulator.styled_screen(), cols, at.row)
                    .map(|(start, end)| (start, end, TerminalSelectionMode::Normal))
            }
        };
        self.selecting = event.click_count == 1;
        cx.notify();
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selecting {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.selecting = false;
            return;
        }
        let at = self.position_at(event.position, true);
        if let Some((_, end, _)) = &mut self.selection
            && *end != at
        {
            *end = at;
            cx.notify();
        }
    }

    fn mouse_up(&mut self, cx: &mut Context<Self>) {
        self.selecting = false;
        if self
            .selection
            .is_some_and(|(start, end, _)| start == end)
        {
            self.selection = None;
            cx.notify();
        }
    }

    /// Full-screen programs have no scrollback, so the wheel moves their cursor.
    fn wheel(&mut self, event: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.emulator.alternate_screen() {
            return;
        }
        let line = self.grid.line.max(1.0);
        self.wheel += f32::from(event.delta.pixel_delta(px(line)).y) / line;
        let lines = self.wheel.trunc();
        self.wheel -= lines;
        if lines != 0.0 {
            let key = match (self.emulator.application_cursor(), lines > 0.0) {
                (true, true) => "\x1bOA",
                (true, false) => "\x1bOB",
                (false, true) => "\x1b[A",
                (false, false) => "\x1b[B",
            };
            self.write(&key.repeat(lines.abs() as usize), false, cx);
        }
        cx.stop_propagation();
    }

    fn status(&self, cx: &App) -> Option<SharedString> {
        let key = match self.phase {
            Phase::Loading => "loading",
            Phase::Creating => "creating",
            Phase::Connecting => "connecting",
            Phase::Disconnected => "disconnected",
            _ => {
                return match self.info.as_ref().map(|info| (info.state, info.exit_code)) {
                    Some((TerminalProcessState::Exited, code)) => {
                        let code = code.map_or_else(|| "—".to_owned(), |code| code.to_string());
                        Some(cx.t_with(NS, "exited", &[("code", &code)]))
                    }
                    Some((TerminalProcessState::Failed, _)) => Some(cx.t(NS, "unavailable")),
                    _ if self.phase == Phase::Closed => Some(cx.t(NS, "closed")),
                    _ => None,
                };
            }
        };
        Some(cx.t(NS, key))
    }

    fn new_button(&self, size: ButtonSize, cx: &mut Context<Self>) -> impl IntoElement {
        let pane = cx.entity();
        button(
            "terminal-new",
            cx.t(NS, "new"),
            ButtonVariant::Primary,
            size,
            Some(icon("plus-outline").size(16.0).into_any_element()),
            false,
            Some(Rc::new(move |_, cx: &mut App| {
                pane.update(cx, |_, cx| cx.emit(PaneEvent::New))
            })),
            cx,
        )
    }

    fn outline_button(
        &self,
        id: &'static str,
        label: SharedString,
        press: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pane = cx.entity();
        button(
            id,
            label,
            ButtonVariant::Outline,
            ButtonSize::Sm,
            None,
            false,
            Some(Rc::new(move |_, cx: &mut App| pane.update(cx, press))),
            cx,
        )
    }

    fn request_hand_back(&mut self, confirmed: bool, cx: &mut Context<Self>) {
        if self.closing || !returnable(self.phase, self.info.as_ref()) {
            return;
        }
        let Some(generation) = self.hand_back.begin(confirmed) else { return };
        self.take_focus |= confirmed;
        let args = json!({"agentId": self.session, "id": self.id, "confirmed": confirmed});
        cx.spawn(async move |pane, cx| {
            let result = transport::unary("terminal/handBack", args).await;
            let _ = pane.update(cx, |pane, cx| {
                pane.hand_back.finish(generation, result);
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn hand_back_action(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        button(
            "terminal-hand-back", cx.t(NS, "handBack.action"), ButtonVariant::Outline,
            ButtonSize::Sm, None, false, None, cx,
        )
        .absolute().top(px(6.)).right(px(14.))
        .bg(p.alias_button_floating_fill)
        .shadow(cx.theme().elevation_soft(p.alias_border_l2))
        .child(hint("terminal-hand-back-tip", cx.t(NS, "handBack.hint"), Side::Bottom).delay(500))
        .on_click(cx.listener(|pane, _, _, cx| pane.request_hand_back(false, cx)))
    }

    fn hand_back_modal(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let pane = cx.weak_entity();
        let cancel: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |window, cx| {
            let _ = pane.update(cx, |pane, cx| {
                if pane.hand_back.confirming {
                    pane.hand_back.clear();
                    pane.focus.focus(window);
                    cx.notify();
                }
            });
        });
        let dismiss = cancel.clone();
        self.cancel_focus.focus(window);
        let footer = div().flex().gap(px(8.))
            .child(button(
                "terminal-hand-back-cancel", cx.t(NS, "handBack.cancel"), ButtonVariant::Outline,
                ButtonSize::Md, None, false, Some(cancel.clone()), cx,
            ).track_focus(&self.cancel_focus).on_key_down(move |event, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    dismiss(window, cx);
                }
            }))
            .child(button(
                "terminal-hand-back-confirm", cx.t(NS, "handBack.action"), ButtonVariant::Primary,
                ButtonSize::Md, None, false, None, cx,
            ).on_click(cx.listener(|pane, _, _, cx| pane.request_hand_back(true, cx))));
        let dialog = modal(&ModalProps {
            title: cx.t(NS, "handBack.confirmTitle").to_string(),
            description: Some(cx.t(NS, "handBack.confirmBody").to_string()),
            close_label: Some(cx.t(NS, "handBack.close").to_string()),
            tone: ModalTone::Warning,
            ..Default::default()
        }, None, Some(footer.into_any_element()), cancel, cx);
        let size = window.viewport_size();
        gpui::deferred(gpui::anchored().position(point(px(0.), px(0.)))
            .child(div().relative().w(size.width).h(size.height).child(dialog)))
            .with_priority(3).into_any_element()
    }

    fn notice(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let status = self.status(cx);
        let ended = self.exited() || self.phase == Phase::Closed;
        let retry = !ended && matches!(self.phase, Phase::Failed | Phase::Disconnected);
        let running = self
            .info
            .as_ref()
            .is_some_and(|info| info.state == TerminalProcessState::Running);
        let read_only = self.phase == Phase::Connected && running && !self.writable;
        if status.is_none() && !retry && !read_only && !self.input_interrupted {
            return None;
        }
        let mut row = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(5.0))
            .bg(cx.theme().palette.alias_bg_layer_2)
            .children(status);
        if read_only {
            row = row.child(cx.t(NS, "readonly")).child(self.outline_button(
                "terminal-control",
                cx.t(NS, "control"),
                Self::connect,
                cx,
            ));
        }
        if self.input_interrupted {
            row = row.child(input_interrupted(cx.global::<dsh_ui_prelude::locale::Catalog>().locale())).child(self.outline_button(
                "terminal-dismiss-input-warning",
                cx.t(dsh_ui_prelude::locale::ns::COMMON, "close"),
                |pane, cx| {
                    pane.input_interrupted = false;
                    cx.notify();
                },
                cx,
            ));
        }
        if retry {
            let reconnect = self.info.is_some() || self.phase == Phase::Disconnected;
            row = row.child(self.outline_button(
                "terminal-retry",
                cx.t(NS, if reconnect { "reconnect" } else { "retry" }),
                |pane, cx| {
                    if pane.info.is_some() {
                        pane.retain(cx)
                    } else {
                        pane.refresh(cx)
                    }
                },
                cx,
            ));
        }
        if ended {
            row = row.child(self.new_button(ButtonSize::Sm, cx));
        }
        Some(row)
    }

    /// Rows `range` with the cursor and selection painted into their cells.
    fn painted_rows(
        &mut self,
        range: Range<usize>,
        focused: bool,
        foreground: Rgba,
        background: Rgba,
    ) -> Vec<TerminalRow> {
        let cols = self.emulator.size().0;
        let mut rows = self.emulator.rows(range.clone());
        let rgb = |color: Rgba| TerminalCellColor::Rgb {
            red: (color.r * 255.0).round() as u8,
            green: (color.g * 255.0).round() as u8,
            blue: (color.b * 255.0).round() as u8,
        };
        let paint = |row: &mut TerminalRow, col: usize, text: Rgba, fill: Rgba| {
            if row.cells.len() <= col {
                row.cells.resize_with(col + 1, || TerminalCell {
                    width: 1,
                    ..TerminalCell::default()
                });
            }
            let style = &mut row.cells[col].style;
            style.inverse = false;
            style.dim = false;
            style.foreground = rgb(text);
            style.background = rgb(fill);
        };
        if let Some((start, end, mode)) = self.selection
            && start != end
        {
            for (ix, row) in rows.iter_mut().enumerate() {
                for col in 0..cols {
                    let at = TerminalGridPosition::new(range.start + ix, col);
                    if terminal_cell_in_selection(at, start, end, mode) {
                        paint(row, col, background, foreground);
                    }
                }
            }
        }
        let (row, col, hidden) = self.emulator.cursor();
        if focused && self.cursor_on && !hidden && range.contains(&row) && col < cols {
            let (fill, accent) =
                terminal_cursor_colors(self.emulator.theme(), foreground, background);
            paint(&mut rows[row - range.start], col, accent, fill);
        }
        rows
    }

    fn screen(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let (family, font_size) = FONT.with_borrow(Clone::clone);
        let family = if family.is_empty() {
            cx.theme().typography.code_family.clone()
        } else {
            family.into()
        };
        let text = window.text_system();
        // Every cell keeps its own glyph, so `->` must not join into an arrow.
        let code_font = gpui::Font {
            features: gpui::FontFeatures::disable_ligatures(),
            ..font(family)
        };
        let font_id = text.resolve_font(&code_font);
        let cell = text
            .ch_advance(font_id, px(font_size))
            .map_or(font_size * 0.6, f32::from);
        // xterm's line box is the font's own height; SF Mono gives 15px at 13px.
        let line = (font_size * 1.15).round();
        self.grid.cell = cell;
        self.grid.line = line;

        if self.take_focus && self.writable {
            self.take_focus = false;
            self.focus.focus(window);
        }
        let focused = self.focus.is_focused(window);
        if focused && self.writable {
            if self.blink.is_none() {
                self.show_cursor(cx);
            }
        } else {
            self.blink = None;
        }

        let viewport = f32::from(self.scroll.bounds().size.height);
        self.follow.observe(
            -f32::from(self.scroll.offset().y),
            f32::from(self.scroll.max_offset().height),
        );
        let total = self.emulator.row_count();
        let top = if self.follow.following {
            self.scroll.scroll_to_bottom();
            (total as f32 * line - viewport).max(0.0)
        } else {
            -f32::from(self.scroll.offset().y)
        };
        let (first, last) = terminal_row_window(total, top, viewport.max(line), line, OVERSCAN);
        let foreground = p.alias_label_primary;
        let background = p.alias_bg_base;
        let rows = self.painted_rows(first..last, focused, foreground, background);
        let theme = self.emulator.theme().clone();
        let (cursor_row, cursor_col, cursor_hidden) = self.emulator.cursor();
        let running = self
            .info
            .as_ref()
            .is_some_and(|info| info.state == TerminalProcessState::Running);
        let cursor_fill = terminal_cursor_colors(&theme, foreground, background).0;
        let cursor_left = px(cursor_col as f32 * cell);
        let cursor_top = px(cursor_row as f32 * line);

        let content = div()
            .relative()
            .flex_none()
            .h(px(total as f32 * line))
            .child(
                gpui::canvas(|_, _, _| (), {
                    let pane = cx.entity();
                    move |bounds, (), _, cx| pane.update(cx, |pane, _| pane.grid.origin = bounds.origin)
                })
                .absolute()
                .inset_0(),
            )
            .children(rows.iter().enumerate().map(|(ix, row)| {
                div()
                    .absolute()
                    .left_0()
                    .top(px((first + ix) as f32 * line))
                    .h(px(line))
                    .whitespace_nowrap()
                    .child(terminal_row_styled_text(row, &theme, foreground, background))
            }))
            .when(!focused && running && !cursor_hidden, |content| {
                content.child(
                    div()
                        .absolute()
                        .left(cursor_left)
                        .top(cursor_top)
                        .w(px(cell))
                        .h(px(line))
                        .border_1()
                        .border_color(cursor_fill),
                )
            })
            .when(!self.composing.is_empty(), |content| {
                content.child(
                    div()
                        .absolute()
                        .left(cursor_left)
                        .top(cursor_top)
                        .h(px(line))
                        .whitespace_nowrap()
                        .bg(background)
                        .underline()
                        .child(SharedString::from(self.composing.clone())),
                )
            });
        div()
            .id("terminal-screen")
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .p(px(PADDING))
            .bg(background)
            .font(code_font)
            .text_size(px(font_size))
            .line_height(px(line))
            .cursor_text()
            .key_context("Terminal")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(|pane, _, _, cx| pane.mouse_up(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|pane, _, _, cx| pane.mouse_up(cx)))
            .on_scroll_wheel(cx.listener(Self::wheel))
            .child(
                gpui::canvas(|_, _, _| (), {
                    let pane = cx.entity();
                    let focus = self.focus.clone();
                    move |bounds, (), window, cx| {
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, pane.clone()),
                            cx,
                        );
                        let available = size(
                            bounds.size.width - px(PADDING * 2.0),
                            bounds.size.height - px(PADDING * 2.0),
                        );
                        window.defer(cx, move |_, cx| {
                            pane.update(cx, |pane, cx| pane.fit(available, cell, line, cx))
                        });
                    }
                })
                .absolute()
                .inset_0(),
            )
            .child(
                scroll_area("terminal-scroll", &self.scroll, Elevation::L1, content, cx)
                    .flex_1()
                    .min_h_0(),
            )
    }
}

impl EntityInputHandler for TerminalPane {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.composing.is_empty()).then(|| 0..self.composing.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composing.clear();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composing.clear();
        // A word the keyboard completes is text; only a single character is a key.
        if std::mem::take(&mut self.control_armed) && text.chars().count() == 1 {
            self.press_key(&text.to_lowercase(), true, cx);
        } else {
            self.write(text, true, cx);
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        text.clone_into(&mut self.composing);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (row, col, _) = self.emulator.cursor();
        let offset = point(
            px(col as f32 * self.grid.cell),
            px(row as f32 * self.grid.line),
        );
        Some(Bounds::new(
            self.grid.origin + offset,
            size(px(self.grid.cell), px(self.grid.line)),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

impl Render for TerminalPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let root = div()
            .flex()
            .flex_col()
            .flex_1()
            .size_full()
            .min_h_0()
            .pt(px(8.0))
            .text_size(px(13.0))
            .text_color(p.alias_label_primary);
        if self.issue == Some(TerminalIssue::MissingTerminal) {
            return root.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(16.0))
                    .p(px(24.0))
                    .text_center()
                    .child(icon("api-outline").size(36.0))
                    .child(
                        div()
                            .max_w(px(220.0))
                            .line_height(px(20.8))
                            .child(cx.t(NS, "missingTerminal")),
                    )
                    .child(self.new_button(ButtonSize::Md, cx)),
            );
        }
        let error = match (self.phase, self.issue) {
            (Phase::Disconnected, _) => None,
            (_, Some(issue)) => Some(cx.t(NS, issue.locale_key()).to_string()),
            _ => self.hand_back.failure.clone()
                .or_else(|| self.error.clone())
                .or_else(|| self.info.as_ref().and_then(|info| info.error.clone())),
        };
        let notice = self.notice(cx).map(IntoElement::into_any_element);
        let screen = self
            .info
            .is_some()
            .then(|| self.screen(window, cx).into_any_element());
        let can_return = !self.closing && returnable(self.phase, self.info.as_ref());
        let action = can_return.then(|| self.hand_back_action(cx).into_any_element());
        let dialog = (can_return && self.hand_back.confirming)
            .then(|| self.hand_back_modal(window, cx));
        let running = self.info.as_ref().is_some_and(|info| info.state == TerminalProcessState::Running);
        let keys = (dsh_ui_prelude::touch::is() && self.writable && running)
            .then(|| self.touch_keys(cx).into_any_element());
        root.children(notice).child(
            div().relative().flex().flex_col().flex_1().min_h_0().children(screen).children(action)
        ).children(keys).children(dialog).children(error.map(|error| {
            div()
                .flex_none()
                .px(px(12.0))
                .py(px(10.0))
                .bg(p.alias_bg_layer_2)
                .child(cx.t_with(NS, "failed", &[("message", &error)]))
        }))
    }
}

/// What the mark of an agent's terminal tab says on hover. A terminal the person took over
/// outside a sandbox has no mark, so it has no text.
fn badge_explanation(info: &WebTerminalInfo, text: impl Fn(&str) -> String) -> Option<String> {
    let sandbox = match info.sandbox_mode {
        Some(TerminalSandboxMode::ReadOnly) => Some(text("badge.readOnlyHint")),
        Some(TerminalSandboxMode::WorkspaceWrite) => Some(text("badge.workspaceWriteHint")),
        _ => None,
    };
    if info.control != TerminalParty::Agent {
        return sandbox;
    }
    let agent = text("badge.agentHint");
    Some(match sandbox {
        Some(sandbox) => format!("{agent} {sandbox}"),
        None => agent,
    })
}

#[cfg(test)]
mod hand_back_tests {
    use super::*;

    #[test]
    fn only_a_connected_running_unreleased_takeover_is_returnable() {
        let mut info: WebTerminalInfo = serde_json::from_value(json!({
            "id":"mock", "title":"mock", "shell":{"path":"mock","args":[],"name":"mock"},
            "cwd":"/", "cols":80, "rows":24, "state":"running", "exitCode":null,
            "origin":"agent", "control":"user"
        })).unwrap();
        assert!(returnable(Phase::Connected, Some(&info)));
        assert!(!returnable(Phase::Connected, None));
        assert!(!returnable(Phase::Disconnected, Some(&info)));
        info.agent_released = Some(true);
        assert!(!returnable(Phase::Connected, Some(&info)));
        info.agent_released = Some(false);
        assert!(returnable(Phase::Connected, Some(&info)));
        info.control = TerminalParty::Agent;
        assert!(!returnable(Phase::Connected, Some(&info)));
        info.control = TerminalParty::User;
        info.origin = TerminalParty::User;
        assert!(!returnable(Phase::Connected, Some(&info)));
        info.origin = TerminalParty::Agent;
        info.state = TerminalProcessState::Exited;
        assert!(!returnable(Phase::Connected, Some(&info)));
    }

    #[test]
    fn the_mark_of_an_agent_terminal_explains_control_and_sandbox() {
        let mut info: WebTerminalInfo = serde_json::from_value(json!({
            "id":"mock", "title":"mock", "shell":{"path":"mock","args":[],"name":"mock"},
            "cwd":"/", "cols":80, "rows":24, "state":"running", "exitCode":null,
            "origin":"agent", "control":"agent", "sandboxMode":"read-only"
        })).unwrap();
        let catalog = dsh_client_ui_core::locale::MessageCatalog::new(dsh_ui_prelude::Locale::En);
        let text = |key: &str| catalog.text(NS, key);
        assert_eq!(
            badge_explanation(&info, text).unwrap(),
            "Opened by the agent. Typing here takes over; the agent can then only read it until you hand it back. \
             Commands run in the agent's read-only sandbox, including commands you type here."
        );
        info.control = TerminalParty::User;
        assert_eq!(
            badge_explanation(&info, text).unwrap(),
            "Commands run in the agent's read-only sandbox, including commands you type here."
        );
        info.sandbox_mode = None;
        assert_eq!(badge_explanation(&info, text), None);
    }

    #[test]
    fn confirmation_requires_a_live_host_challenge_and_is_single_use() {
        let mut state = HandBack::default();
        assert!(state.begin(true).is_none());
        let stale = state.begin(false).unwrap();
        assert!(state.begin(false).is_none());
        state.clear();
        let current = state.begin(false).unwrap();
        let challenge: TerminalHandBackOutcome = serde_json::from_value(json!("needs-confirmation")).unwrap();
        state.finish(stale, Ok(challenge));
        assert!(!state.confirming);
        state.finish(current, Ok(challenge));
        assert!(state.confirming);
        state.clear(); // cancel
        assert!(state.begin(true).is_none());
        let next = state.begin(false).unwrap();
        state.finish(next, Ok(challenge));
        let confirmed = state.begin(true).unwrap();
        assert!(state.begin(true).is_none());
        state.finish(confirmed, Err("mock failure".into()));
        assert_eq!(state.failure.as_deref(), Some("mock failure"));
        assert!(state.begin(true).is_none());
        assert!(state.begin(false).is_some());
        assert!(state.failure.is_none());
    }
}
