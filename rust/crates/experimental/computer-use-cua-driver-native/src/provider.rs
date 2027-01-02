//! One computer-use provider: the tools for the model, and the permission
//! page's reads and actions.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use dsh_attachment_attachment::units::u009a::store::AttachmentStore;
use dsh_attachment_attachment::units::u009a::types::{ImageMediaType, SaveImageAttachment};
use dsh_core_agent::Agent;
use dsh_core_tools::units::u022b::{
    ContentBlock, DefineToolOptions, GenericCallView, HarnessError, TOOL_ABORTED, ToolCallView,
    ToolDefinition, ToolRunContext, define_tool,
};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{self, Value, json};
use dsh_prelude::tokio;

use crate::access::{
    Application, ApplicationAccess, AskFailure, confirm_foreground, confirm_full_control, confirm_risk,
};
use crate::brief::brief;
use crate::catalog::{
    self, MODEL_3D, CAPABILITIES, CLOSEUP, DRAW, GESTURE, PARK, PREFIX, STEP_TOOLS, STEPS, SYSTEM_GESTURE, SYSTEM_KEY, TOOLS, Target, Tool,
};
use crate::gestures;
use crate::grants::Foreground;
use crate::helper::Helper;
use crate::interrupt::{self, Interrupt};
use crate::looks;
use crate::observation;
use crate::outcome::{self, Observed, Pictures};
use crate::retries::{Failures, PICTURE_AFTER};
use crate::risky::risks;
use crate::steps::{self, Place};
use crate::timing::{self, Stage};
use crate::windows::{self, Views, Window};

mod ahead;
pub mod apps;
mod capabilities;
mod draw;
mod hint;
pub mod live;
mod model;
mod normalized;
mod places;
mod quiet;
mod system_input;
pub mod web;

#[cfg(test)]
mod tests;

/// The service the permission page's routes read.
pub const SERVICE: &str = "nativeComputerUse";

pub const DRIVER_FAILED: &str = "CUA_DRIVER_FAILED";
/// A batch of several actions in a canvas application, refused before any
/// input: its steps report delivery, not what they did.
pub const ONE_AT_A_TIME: &str = "CUA_CANVAS_ONE_ACTION";
pub const INVALID_RESULT: &str = "CUA_DRIVER_INVALID_RESULT";
pub const PERMISSION_REQUIRED: &str = "COMPUTER_USE_PERMISSION_REQUIRED";

/// How long a parked window that moved takes to be where it is now.
const ROOM_SETTLES: Duration = Duration::from_millis(250);

/// How long an application may take to show a window after it was opened.
const OPENING: Duration = Duration::from_secs(5);
/// The same for an application that was running already.
const REOPENING: Duration = Duration::from_millis(2500);
/// How long a running application may take to show a file or page it was given.
const SHOWING: Duration = Duration::from_millis(1500);
/// The bundle ID of Control Center, which the helper opens as a panel.
const CONTROL_CENTER: &str = "com.apple.controlcenter";
/// The bundle ID of Finder, which runs all the time, often without a window.
const FINDER: &str = "com.apple.finder";
/// Failed background actions in a row in one window after which DSH asks the
/// person for the real pointer and keyboard.
const ESCALATE_AFTER: u32 = 2;
/// The driver's code for steps it did not begin, and what it says then.
const INVALID_BATCH: &str = "invalid_batch";
const NOT_BEGUN: &str = "rejected before running anything";
/// The driver's code for a drop-down without the wanted option.
const NO_SUCH_OPTION: &str = "no_such_option";
/// A picture with fewer numbered marks than this, such as a canvas
/// application's, also lists the text read off it.
pub(crate) const FEW_MARKS: usize = 8;
/// Why the rest of a batch did not run when the person sent a message.
const MESSAGE_WAITS: &str = "the person sent a message, which you get next. Read it before going on.";
/// Interval between pictures while a step's look waits to hold.
const LOOK_POLL: Duration = Duration::from_millis(150);
/// How long the application found for a call counts as found. No person
/// answers a question in less.
const FRESH: Duration = Duration::from_millis(250);
/// How often a running gesture looks whether its approval still holds.
const APPROVAL_LOOK: Duration = Duration::from_millis(50);
/// Longest wait for the text on a picture.
const TEXT_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// Told to the agent once, in the result of the call where the person gave
/// full control of the chat.
const FULL_CONTROL_NOTE: &str = "The person gave you full control of this chat. Foreground input in any window, and any application they have not denied, now run without asking, also in later turns, until they press Stop or an hour passes without foreground input. Keep to background input where it works; use foreground input for a step that failed in the background, or in an application that needs it. Window reads, and the read after each action, now include a picture of the window.";

/// What the composition provides to the tools.
#[async_trait]
pub trait Host: Send + Sync {
    /// Only the host can advertise an active, holdable blocking deadline.
    /// Timed system input is a single action, never a lasting grant.
    fn timed_foreground(&self) -> bool { false }

    /// Only compositions with the original UI prerequisites may emit this
    /// notice. True means a human acknowledgement or explicit dismissal.
    async fn first_use(
        &self, _agent: &Arc<Agent>, _exec: &ToolRunContext, _question: Value,
    ) -> Result<bool, AskFailure> { Ok(false) }

    /// Attendance can affect only this application's optional default timer.
    async fn ask_application(
        &self, agent: &Arc<Agent>, exec: &ToolRunContext, question: Value, _attended: bool,
    ) -> Result<Value, AskFailure> {
        self.ask(agent, exec, question).await
    }

    /// Ask the user of `exec`'s chat one question.
    async fn ask(
        &self,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
        question: Value,
    ) -> Result<Value, AskFailure>;

    /// The chat that `agent`, a subagent, works for.
    fn root_chat(&self, _agent: &Arc<Agent>) -> Option<String> { None }

    /// Where screenshots are kept.
    fn attachments(&self) -> Arc<dyn AttachmentStore>;
}

/// The native driver has no getApp handle operation. Only its explicit named
/// application selection paths correspond to it, not PID actions or batches.
fn selects_application(tool: &Tool, arguments: &Value) -> bool {
    matches!(tool.name, "get_window_state" | "list_windows" | "launch_app")
        && arguments["pid"].is_null()
        && arguments["app"].as_str().is_some_and(|name| !name.trim().is_empty())
}

/// Identities resolved by the helper, not window titles or process names.
struct Destination {
    window: i64,
    app: Application,
    generation: u64,
}

/// An approval of one call cannot silently turn into a lasting approval. The
/// clock, turn and destination refusals are checked again at each actual send.
struct InputCheck<'a> {
    call: &'a live::Call,
    session: &'a str,
    app: &'a Application,
    window: i64,
    once: Option<Instant>,
    destinations: &'a [Destination],
}

fn expired_approval() -> HarnessError {
    HarnessError::harness(
        "Foreground approval expired or was withdrawn. Read the window before asking again.",
        "FOREGROUND_APPROVAL_EXPIRED",
    )
}

impl InputCheck<'_> {
    fn validate(&self, access: &ApplicationAccess, now: Instant) -> Result<(), HarnessError> {
        self.call.ready_for_input()?;
        if !self.call.system_input_allowed() {
            return Err(system_input::refused());
        }
        self.call.authorize(self.app)?;
        access.generation(self.session, self.app)?;
        for destination in self.destinations {
            self.call.authorize(&destination.app)?;
            if access.generation(self.session, &destination.app)? != destination.generation {
                return Err(expired_approval());
            }
        }
        // Permission reads can wait for an in-progress store transaction.
        // Never use an earlier timestamp to stretch a one-off approval.
        self.call.ready_for_input()?;
        let now = now.max(Instant::now());
        let approved = match self.once {
            Some(at) => now < at + crate::grants::ONCE_FOR,
            None => self.call.granted(self.app, self.window, now),
        };
        if !approved || (!self.destinations.is_empty() && !self.call.full()) {
            return Err(expired_approval());
        }
        Ok(())
    }

    /// This check for a call that is approved now and sends input for `takes`
    /// in several requests: an approval of one call holds until it has ended.
    /// Stop, a takeover and withdrawn access still end it.
    fn while_it_runs(&self, access: &ApplicationAccess, takes: Duration) -> Result<Self, HarnessError> {
        /// For the pictures between the requests.
        const SPARE: Duration = Duration::from_secs(10);
        let now = Instant::now();
        self.validate(access, now)?;
        let ends = (now + takes + SPARE).checked_sub(crate::grants::ONCE_FOR);
        let once = self.once.map(|at| ends.map_or(at, |ends| at.max(ends)));
        Ok(Self { once, ..*self })
    }
}

/// The provider behind the tools and the permission page.
pub struct ComputerUse {
    helper: Helper,
    access: ApplicationAccess,
    host: Arc<dyn Host>,
    /// Both macOS permissions were seen. macOS restarts DSH when one is removed.
    permitted: AtomicBool,
    /// Screen Recording was missing at the last check.
    blind: AtomicBool,
    /// Every full read includes a picture; see `Rollout::pictures`.
    pictures: AtomicBool,
    /// Whether the person lets the model ask for the front and the pointer.
    system_input: system_input::SystemInput,
    /// The icon of the application the user allows. The permission page reads
    /// the status every second or two while the user is in System Settings.
    icon: tokio::sync::OnceCell<Value>,
    views: Mutex<Views>,
    failures: Mutex<Failures>,
    /// Each window's latest picture, by window, for the positions of
    /// `gesture`.
    frames: Mutex<std::collections::HashMap<i64, Frame>>,
    /// Each window's latest picture and its controls, to tell what an action
    /// was aimed at and whether it changed anything.
    shown: Mutex<Pictures>,
    /// The canvases the agent draws on, the oldest first.
    easels: Mutex<Vec<draw::Easel>>,
    /// Drawings that go on while their agent plans.
    ahead: ahead::Ahead,
    /// The Blender of each chat that models.
    blenders: model::Blenders,
    places: places::Places,
    board: timing::Board,
}

/// What became of one request of the input stream.
struct Played {
    /// Its parts that were sent, without the waits, when it was stopped.
    sent: usize,
    /// The person stopped the call.
    stopped: bool,
    error: Option<String>,
    /// The strokes followed the canvas, as [`draw`] reads it.
    followed: Option<draw::Followed>,
}

/// How the helper begins when no application has the name it was given.
const NO_APPLICATION: &str = "No application matches";

/// What every refusal of input that a system prompt would receive says.
const PROMPT: &str = "security or consent prompt";

/// The part of a window's picture under `prompt`, as left, top, right and
/// bottom in its pixels. Both frames are x, y, width and height in points.
/// `None` when the prompt is beside the window.
fn covers(prompt: [f64; 4], window: [f64; 4], picture: (f64, f64)) -> Option<[f64; 4]> {
    let along = |axis: usize, pixels: f64| {
        let scale = pixels / window[axis + 2];
        let start = (prompt[axis] - window[axis]) * scale;
        let end = start + prompt[axis + 2] * scale;
        (start.clamp(0.0, pixels), end.clamp(0.0, pixels))
    };
    let ((left, right), (top, bottom)) = (along(0, picture.0), along(1, picture.1));
    (left < right && top < bottom).then_some([left, top, right, bottom])
}

/// What a window's latest picture says about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame {
    /// The picture's width and height in pixels.
    pub(crate) picture: (f64, f64),
    /// The window on screen when it was taken, in points: x, y, width and
    /// height. `None` when the driver did not report it.
    pub(crate) bounds: Option<[f64; 4]>,
}

/// How far inside its edge a window still takes a press as a resize, in
/// points.
const RESIZE_EDGE: f64 = 5.0;

impl Frame {
    /// The least distance from an edge, in pixels of the picture, where a
    /// press does not resize the window, when (`x`, `y`) is nearer than that.
    fn resizes(&self, x: f64, y: f64) -> Option<f64> {
        let [.., width, height] = self.bounds?;
        let near = |at: f64, pixels: f64, points: f64| {
            let edge = RESIZE_EDGE * pixels / points;
            (at.min(pixels - at) < edge).then_some(edge.ceil())
        };
        near(x, self.picture.0, width).or_else(|| near(y, self.picture.1, height))
    }

    /// A position in pixels of the picture, as a point on screen.
    fn on_screen(&self, x: f64, y: f64) -> Result<(f64, f64), String> {
        let (fx, fy) = gestures::inside(self.picture, x, y)?;
        let [left, top, width, height] = self
            .bounds
            .ok_or("DSH does not know where this window is: read it again")?;
        Ok((left + fx * width, top + fy * height))
    }
}

impl ComputerUse {
    pub fn new(helper: Helper, access: ApplicationAccess, host: Arc<dyn Host>) -> Self {
        let board = timing::Board::new(helper.beside_home("timings.json"));
        let system_input = system_input::SystemInput::load(helper.beside_home("settings.json"));
        Self {
            system_input,
            helper,
            board,
            access,
            host: Arc::new(hint::Waiting(host)),
            permitted: AtomicBool::new(false),
            blind: AtomicBool::new(false),
            pictures: AtomicBool::new(crate::rollout::rollout().pictures),
            icon: tokio::sync::OnceCell::new(),
            views: Mutex::default(),
            failures: Mutex::default(),
            frames: Mutex::default(),
            shown: Mutex::default(),
            easels: Mutex::default(),
            ahead: ahead::Ahead::default(),
            blenders: model::Blenders::default(),
            places: places::Places::default(),
        }
    }

    /// The tool definitions to register.
    ///
    /// # Errors
    /// A definition does not compile.
    pub fn tools(self: &Arc<Self>) -> Result<Vec<ToolDefinition>, HarnessError> {
        TOOLS
            .iter()
            .filter(|tool| tool.name != PARK || crate::rollout::rollout().park)
            .map(|tool| self.tool(tool))
            .collect()
    }

    fn tool(self: &Arc<Self>, tool: &'static Tool) -> Result<ToolDefinition, HarnessError> {
        let provider = self.clone();
        define_tool(DefineToolOptions {
            name: format!("{PREFIX}{}", tool.name),
            description: tool.description.into(),
            parameters: (tool.parameters)(),
            output_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "content": { "type": "array", "items": { "type": "json" }, "required": true },
                    "application": { "type": "string" },
                    // For plugins that watch the calls: the model reads `content`.
                    "structuredContent": { "type": "json" },
                },
            }),
            render: Arc::new(|_, output| {
                let mut content = output["content"].clone();
                for block in content.as_array_mut().into_iter().flatten() {
                    if let Some(said) = block["text"].as_str() {
                        block["text"] = json!(brief(said));
                    }
                }
                let mut content = serde_json::from_value::<Vec<ContentBlock>>(content)
                    .map_err(|error| HarnessError::harness(error.to_string(), INVALID_RESULT))?;
                content.retain(|block| !matches!(block, ContentBlock::Text { text, .. } if text.is_empty()));
                Ok(content)
            }),
            presentation_meta: Some(Arc::new(|_, output| {
                Ok(json!({ "application": output["application"] }))
            })),
            defer_loading: None,
            timeout_ms: None,
            is_concurrency_safe: None,
            execute: Arc::new(move |arguments, exec| {
                let provider = provider.clone();
                Box::pin(async move {
                    let signal = exec.signal();
                    let reason = || signal.reason().unwrap_or_else(
                        || HarnessError::abort("tool call aborted", TOOL_ABORTED),
                    );
                    let call = timing::scope(provider.call(tool, arguments, &exec));
                    Interrupt::default().until(signal.wait(), reason, call).await.map_err(|mut error| {
                        error.message = brief(&error.message);
                        error
                    })
                })
            }),
            project_content: None,
            finalize_content: None,
            present_call: Some(Arc::new(move |arguments| {
                Some(ToolCallView::Generic(GenericCallView {
                    title: title(tool, arguments),
                    kind: Some(tool.kind),
                    ..Default::default()
                }))
            })),
            present_result: None,
        })
    }

    async fn call(
        self: &Arc<Self>,
        tool: &Tool,
        mut arguments: Value,
        exec: &ToolRunContext,
    ) -> Result<Value, HarnessError> {
        if let Some(arguments) = arguments.as_object_mut() {
            gestures::action_modifiers(tool.name, arguments)
                .map_err(|error| dsh_core_tools::units::u022b::tool_args_error(&[error]))?;
        }
        if tool.name == DRAW && arguments["ahead"] == true && arguments["delivery_mode"] == "foreground" {
            return Err(dsh_core_tools::units::u022b::tool_args_error(&[
                "ahead draws in the background only: leave out delivery_mode, or draw without ahead".into(),
            ]));
        }
        with_texts(tool.name, &mut arguments);
        let picture = |window: i64| self.frames.lock().unwrap().get(&window).map(|frame| frame.picture);
        normalized::to_pixels(tool.name, &mut arguments, &picture)
            .map_err(|error| dsh_core_tools::units::u022b::tool_args_error(&[error]))?;
        let agent = exec.agent.as_ref().ok_or_else(|| {
            HarnessError::harness("Computer use needs a chat.", "TOOL_CONTEXT_UNAVAILABLE")
        })?;
        let model = agent.model_current().map(|selection| selection.model);
        let mut clock = timing::Clock::start(
            tool.name,
            agent.id().to_string(),
            model.unwrap_or_default(),
            &self.board,
        );
        let run = self.after_what_goes_on(tool, arguments, agent, exec, &mut clock);
        let result = if tool.name == STEPS {
            interrupt::until_message(agent, run).await
        } else {
            run.await
        };
        clock.finish(result.as_ref().err());
        result
    }

    /// [`Self::timed_call`] once what this chat left going has ended; the
    /// answer begins with how that went. Input planned for after work that
    /// failed, or that a message of the person cut short, is not sent.
    async fn after_what_goes_on(
        self: &Arc<Self>,
        tool: &Tool,
        arguments: Value,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
        clock: &mut timing::Clock<'_>,
    ) -> Result<Value, HarnessError> {
        let Some((what, went)) = self.went_ahead(&agent.id().to_string()).await else {
            return self.timed_call(tool, arguments, agent, exec, clock).await;
        };
        let went = went.and_then(|content| {
            let said = joined(&content);
            if said.contains(MESSAGE_WAITS) { Err(failed(said)) } else { Ok(content) }
        });
        let mut first = match went {
            Err(mut error) if tool.kind != catalog::READ => {
                error.message = format!("The {what} before this did not finish, so {} was not sent. {}", tool.name, error.message);
                return Err(error);
            }
            Err(error) => vec![text(&format!("The {what} before did not finish: {}", error.message))],
            Ok(mut content) => {
                if let Some(said) = content.first_mut().and_then(|block| block.get_mut("text")) {
                    *said = json!(format!("The {what} before: {}", said.as_str().unwrap_or_default()));
                }
                content
            }
        };
        match self.timed_call(tool, arguments, agent, exec, clock).await {
            Ok(mut answer) => {
                if let Some(content) = answer["content"].as_array_mut() {
                    first.append(content);
                    *content = first;
                }
                Ok(answer)
            }
            Err(mut error) => {
                error.message = format!("{}\n{}", joined(&first), error.message);
                Err(error)
            }
        }
    }

    async fn timed_call(
        self: &Arc<Self>,
        tool: &Tool,
        mut arguments: Value,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
        clock: &mut timing::Clock<'_>,
    ) -> Result<Value, HarnessError> {
        let call = live::Call::enter(self, agent, tool.name).await?;
        clock.entered();
        let session = agent.id().to_string();
        // Each chat keeps its own element tokens and cursor in the driver. The
        // whole id: chats of one schedule share its first characters.
        arguments["session"] = json!(session);
        if tool.name == CAPABILITIES {
            clock.ready();
            let abilities = self.capabilities(&session).await;
            return Ok(json!({ "content": [text(&abilities.to_string())] }));
        }
        if tool.name == SYSTEM_GESTURE || tool.name == SYSTEM_KEY {
            // The keys go to whatever is in front, which can be Finder.
            for risk in risks(tool.name, &arguments, true) {
                clock.asking(confirm_risk(&risk, None, |question| self.host.ask(agent, exec, question))).await?;
            }
            let content = self
                .system_gesture(&call, &session, &arguments, agent, exec, clock)
                .await;
            return Ok(json!({ "content": content? }));
        }
        if tool.target == Target::None {
            clock.ready();
            let answer = self.driver(tool.name, &arguments).await?;
            let mut output = json!({ "content": self.content(&session, &answer).await? });
            if tool.name == "list_apps" {
                output["structuredContent"] = windows::running(&answer);
            }
            return Ok(output);
        }
        if tool.name == "list_windows" && let Some(given) = arguments.as_object_mut() {
            // Models also give it the options of get_window_state.
            given.retain(|name, _| !matches!(name.as_str(), "max_elements" | "picture" | "query"));
        }
        if tool.name == "list_windows"
            && arguments["pid"].is_null()
            && arguments["app"].as_str().is_none_or(|name| name.trim().is_empty())
        {
            self.check_permissions().await?;
            clock.ready();
            let (content, windows) = self.windows_in_use(&session, &arguments, None).await?;
            return Ok(json!({ "content": content, "structuredContent": { "windows": windows } }));
        }
        if tool.name == MODEL_3D {
            arguments["app"] = json!(crate::modelling::APPLICATION);
        }
        let spot = places::Spot::named(tool, &arguments);
        if spot == Some(places::Spot::Screen) {
            return self.whole_screen(tool, &session, agent, exec, clock).await;
        }
        self.name_process(tool, &session, &mut arguments)?;
        let attended = if !agent.is_subagent() && selects_application(tool, &arguments) {
            clock.asking(self.access.first_use(|question| {
                self.host.first_use(agent, exec, question)
            })).await?
        } else { false };
        self.check_permissions().await?;
        let application = match self.resolve(tool, &arguments).await {
            Err(error) if tool.name == MODEL_3D && error.message.starts_with(NO_APPLICATION) => {
                return Err(failed("Blender is not installed on this Mac. Tell the person; it is free at blender.org.".into()));
            }
            // A page or a document is often named instead of its application.
            Err(mut error) if error.message.starts_with(NO_APPLICATION) => {
                let named = arguments["app"].as_str();
                let (content, windows) = self.windows_in_use(&session, &arguments, named).await?;
                if tool.name == "list_windows" {
                    return Ok(json!({ "content": content, "structuredContent": { "windows": windows } }));
                }
                error.message = format!("{}\n{}", error.message, joined(&content));
                return Err(error);
            }
            found => found?,
        };
        let looked_up = Instant::now();
        refuse_itself(&application)?;
        call.authorize(&application)?;
        // Full control of the chat covers every application the person has
        // not denied or revoked; any other use asks once per application.
        let full = live::full_control(&session) && !self.access.denied(&session, &application);
        if !full {
            let ask = async |mut question: Value| {
                if let Some(icon) = self.icon(&application).await {
                    question["questions"][0]["intent"]["subject"]["icon"] = json!(icon);
                }
                self.host.ask_application(agent, exec, question, attended).await
            };
            let admitted = self.access.admit_with_revocation(&session, &application, ask, || {
                live::revoke(self, Some(&application.id()));
                apps::end(self, &application.id());
            });
            clock.asking(admitted).await?;
        }
        if let Some(spot) = spot {
            self.at(spot, &application, &mut arguments).await?;
        }
        if arguments["window_id"].as_i64().is_some_and(|id| self.places.holds(id)) {
            arguments["picture"] = json!(false);
        }
        for risk in risks(tool.name, &arguments, application.bundle_id.as_deref() == Some(FINDER)) {
            let asked = confirm_risk(&risk, Some(&application), |question| self.host.ask(agent, exec, question));
            clock.asking(self.access.during(&session, &application, asked)).await?;
        }
        if tool.name == MODEL_3D {
            return self.model(&call, &application, full, &arguments, agent, exec, clock).await;
        }
        // Before anything that asks or aims. `scope` is no parameter of DSH's,
        // but the driver would move the real pointer for it.
        if foreground_actions(tool.name, &arguments).is_some() || arguments["scope"] == "desktop" {
            self.check_system_input()?;
        }
        let destinations = if tool.name == GESTURE {
            self.reach_across(&call, &session, &arguments, agent, exec).await?
        } else {
            Vec::new()
        };
        if observation::canvas_app(&application.name) {
            with_key_codes(tool.name, &mut arguments);
        }
        let foreground = foreground_actions(tool.name, &arguments);
        // An approval of this call alone must be used promptly.
        let mut approved_once = None;
        let mut full_given = false;
        let mut answered = None;
        if let Some(actions) = &foreground {
            let Some(window) = arguments["window_id"].as_i64().filter(|id| *id > 0) else {
                return Err(dsh_core_tools::units::u022b::tool_args_error(&[
                    "Foreground control needs a specific window_id.".into(),
                ]));
            };
            let lasting = crate::rollout::rollout().grants && !self.host.timed_foreground();
            if !(lasting && call.granted(&application, window, Instant::now())) {
                let answer = clock.asking(self.access.during(&session, &application, confirm_foreground(
                    &application, actions, lasting, |question| self.host.ask(agent, exec, question),
                ))).await;
                answered = Some(Instant::now());
                match answer {
                    Ok(Foreground::Once) => approved_once = Some(Instant::now()),
                    Ok(answer) => {
                        full_given = answer == Foreground::Chat;
                        call.grant(answer, &application, window, Instant::now());
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        // A gesture from one window to another moves the real pointer over
        // other applications, so it needs the whole Mac.
        if tool.name == GESTURE
            && gestures::windows(&arguments["events"])
                .iter()
                .any(|id| arguments["window_id"].as_i64() != Some(*id))
            && foreground.is_some()
            && !call.full()
        {
            return Err(failed(
                "A foreground gesture that reaches another window uses the real pointer and needs full control of this chat. The person can allow full control when DSH asks."
                    .into(),
            ));
        }
        let current = self.still(tool, &arguments, &application, looked_up).await?;
        if current.id() != application.id() || (foreground.is_some() && current.pid != application.pid) {
            return Err(HarnessError::harness(
                "The application changed while the user was asked. List the windows again.",
                DRIVER_FAILED,
            ));
        }
        let check = foreground.as_ref().map(|_| InputCheck {
            call: &call, session: &session, app: &current,
            window: arguments["window_id"].as_i64().expect("validated foreground window"),
            once: approved_once, destinations: &destinations,
        });
        if let Some(guard) = &check {
            guard.validate(&self.access, Instant::now())?;
        }
        call.authorize(&current)?;
        // A list of windows is no use of the application (rc.4: an operation
        // in a window, or an opened application).
        let _operation = (tool.name != "list_windows")
            .then(|| apps::Operation::begin(self, agent, self.host.root_chat(agent), &current));
        if tool.name == PARK {
            let content = self.park(&call, &current, &arguments, agent, exec, clock).await;
            return Ok(json!({ "content": content?, "application": current.name }));
        }
        // Under full control the person gave the Mac away.
        if foreground.is_some() && !call.full() {
            self.wait_for_quiet(tool.name != "bring_to_front", answered).await?;
        }
        let _foreground = foreground
            .is_some()
            .then(|| live::ForegroundCall::begin(&call));
        if foreground.is_some() {
            live::host_clear().await;
        }
        // Under full control the window the agent works in stays the active
        // one; otherwise the app the person had in front gets it back. Sent
        // with every call, so the end of full control takes effect at once.
        // An older helper does not know the request; the call still runs.
        let keep = call.full();
        _ = self
            .helper
            .request(json!({ "method": "keep_front", "keep": keep }))
            .await;
        clock.ready();
        let place = json!({ "window_id": arguments["window_id"], "session": arguments["session"] });
        let shown = place["window_id"].as_i64().filter(|id| *id > 0 && tool.name != "list_windows");
        if let Some(window) = shown {
            hint::work(self, agent, window);
        }
        if current.bundle_id.as_deref() == Some(CONTROL_CENTER) && tool.name != "list_windows" {
            live::close_control_center_when_done(self, &call);
        }
        let content = if arguments["ahead"] == true && foreground.is_none() && [STEPS, GESTURE, DRAW].contains(&tool.name) {
            self.act_ahead(tool, &current, arguments, agent).await
        } else {
            self.access
                .during(&session, &current, self.reach(tool, &current, arguments, Some(&call), check.as_ref()))
                .await
        };
        // The border's minute counts from the end of the action.
        if let Some(window) = shown {
            hint::work(self, agent, window);
        }
        let mut content = match content {
            Err(error)
                if foreground.is_none()
                    && error.code.as_deref() == Some(DRIVER_FAILED)
                    && !interrupt::now() =>
            {
                return Err(self
                    .after_background_failure(error, tool, &current, &place, &call, agent, exec)
                    .await);
            }
            content => content?,
        };
        if let Some(note) = call.watch_note() {
            content.push(text(note));
        }
        if full_given {
            content.push(text(FULL_CONTROL_NOTE));
        }
        let (pid, windows) = call.used().map_or((current.pid, Vec::new()), |(pid, windows)| (Some(pid), windows));
        let mut described = windows::described(&current, pid, &windows);
        if place["window_id"].is_i64() {
            described["window_id"] = place["window_id"].clone();
        }
        Ok(json!({ "content": content, "application": current.name, "structuredContent": described }))
    }

    /// A background action failed. After [`ESCALATE_AFTER`] failures in a row
    /// in one window, ask the person once per turn for the real pointer and
    /// keyboard, and tell the agent how to go on. The failed action is never
    /// repeated here: typing or a drag could then apply twice.
    #[allow(clippy::too_many_arguments)]
    async fn after_background_failure(
        &self,
        mut error: HarnessError,
        tool: &Tool,
        application: &Application,
        arguments: &Value,
        call: &live::Call,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
    ) -> HarnessError {
        let acts =
            tool.name == STEPS || catalog::is_input(tool.name);
        let (Some(pid), Some(window)) = (
            application.pid,
            arguments["window_id"].as_i64().filter(|id| *id > 0),
        ) else {
            return error;
        };
        let session = arguments["session"].as_str().unwrap_or_default();
        let failures = self.failures.lock().unwrap().count(session, pid, window);
        if !acts
            || failures < ESCALATE_AFTER
            || error.message.contains(NOT_BEGUN)
            || !self.system_input_allowed()
            || call.declined()
        {
            return error;
        }
        let redo =
            "Redo the step that did not run with delivery_mode: \"foreground\" and this window_id.";
        let lasting = crate::rollout::rollout().grants && !self.host.timed_foreground();
        let note = if lasting && call.granted(application, window, Instant::now()) {
            format!(
                "Background input failed {failures} times in a row here, and you may use the real pointer and keyboard. {redo}"
            )
        } else {
            let actions = format!("{} (background input failed)", tool.name);
            let chat = agent.id().to_string();
            let asked = self.access.during(
                &chat,
                application,
                confirm_foreground(application, &actions, lasting, |question| {
                    self.host.ask(agent, exec, question)
                }),
            );
            match asked.await {
                Ok(Foreground::Once) => format!(
                    "Background input failed here, and the person allowed the real pointer and keyboard once. {redo} They may be asked again."
                ),
                Ok(answer) => {
                    call.grant(answer, application, window, Instant::now());
                    let full = if answer == Foreground::Chat {
                        format!(" {FULL_CONTROL_NOTE}")
                    } else {
                        String::new()
                    };
                    format!(
                        "Background input failed here, so DSH asked the person for the real pointer and keyboard, and they allowed it.{full} {redo}"
                    )
                }
                Err(error) if error.code.as_deref() != Some("FOREGROUND_NOT_APPROVED") => return error,
                Err(_) => {
                    call.decline();
                    "Background input failed here, and the person declined the real pointer and keyboard for this turn. Keep using background input, or change the approach.".to_owned()
                }
            }
        };
        error.message = format!("{}\n{note}", error.message);
        error
    }

    /// Move one window onto the hidden display after the person approves this
    /// time. It goes back when this turn ends, on Stop and when the helper
    /// exits.
    async fn park(
        self: &Arc<Self>,
        call: &live::Call,
        application: &Application,
        arguments: &Value,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
        clock: &mut timing::Clock<'_>,
    ) -> Result<Vec<Value>, HarnessError> {
        if !crate::rollout::rollout().park {
            return Err(failed("Parking windows is turned off on this Mac.".into()));
        }
        let session = agent.id().to_string();
        let (Some(pid), Some(window)) = (
            application.pid,
            arguments["window_id"].as_i64().filter(|id| *id > 0),
        ) else {
            return Err(dsh_core_tools::units::u022b::tool_args_error(&[
                "park_window needs pid and window_id.".into(),
            ]));
        };
        self.access
            .during(
                &session,
                application,
                crate::access::confirm_park(application, |question| {
                    self.host.ask(agent, exec, question)
                }),
            )
            .await?;
        let owner = self.helper.request(json!({"method":"application", "pid":pid, "windowId":window}))
            .await.map_err(failed)?;
        let owner = Application::from_helper(&owner);
        if owner.id() != application.id() || owner.pid != Some(pid) {
            return Err(expired_approval());
        }
        clock.ready();
        interrupt::acting();
        let parked = self.helper.request_checked(
            json!({"method":"park", "action":"park", "pid":pid, "window_id":window}),
            || {
                call.authorize(application)?;
                self.access.generation(&session, application)?;
                call.ready_for_input()
            },
        ).await?.map_err(failed)?;
        live::restore_when_done(self, call, pid, window);
        let minimized = if parked["was_minimized"] == true {
            " It was minimized and is open there now."
        } else {
            ""
        };
        Ok(vec![text(&format!(
            "Window {window} is on a hidden display, at {}x{} points.{minimized} Read it with get_window_state and keep using background input. It goes back when this turn ends.",
            parked["width"], parked["height"],
        ))])
    }

    /// Run a call in the application the user allowed.
    async fn reach(
        &self,
        tool: &Tool,
        application: &Application,
        mut arguments: Value,
        call: Option<&live::Call>,
        check: Option<&InputCheck<'_>>,
    ) -> Result<Vec<Value>, HarnessError> {
        arguments.as_object_mut().expect("validated tool arguments").remove("app");
        if tool.target == Target::Installed {
            arguments["name"] = opened_by(application);
            // What is asked for opens in a window of its own or changes one.
            let before = match application.pid {
                Some(pid) if arguments["urls"].is_array() => self.windows(pid, &arguments).await.ok(),
                _ => None,
            };
            let answer = self.driver_checked(tool.name, &arguments, check).await?;
            let mut content = self.content(arguments["session"].as_str().unwrap_or_default(), &answer).await?;
            if let Some(pid) = answer["structuredContent"]["pid"].as_i64() {
                if let Some(call) = call {
                    call.uses(pid, windows::listed(&answer));
                }
                content.append(&mut self.first_look(application, pid, before, &arguments, call).await);
            }
            return Ok(content);
        }
        if tool.name == STEPS
            && observation::canvas_app(&application.name)
            && arguments["steps"]
                .as_array()
                .is_some_and(|steps| steps.len() > 1 && steps.iter().any(unlooked))
        {
            return Err(HarnessError::harness(
                format!(
                    "{} draws its own interface, so a step's result shows only in the picture. Give every action step a look (changed: true, text or no_text) so DSH checks the picture after it, or run one action at a time and look at the picture after each.",
                    application.name
                ),
                ONE_AT_A_TIME,
            ));
        }
        let acts = tool.name == STEPS
            || tool.name == "invoke_menu"
            || [GESTURE, DRAW].contains(&tool.name)
            || STEP_TOOLS.contains(&tool.name);
        // Omission means 'background preferred' in the SDK, not strict
        // background. Explicit foreground requests are approved in call().
        if acts
            && ![STEPS, "set_value", GESTURE].contains(&tool.name)
            && arguments["delivery_mode"] != "foreground"
        {
            arguments["delivery_mode"] = json!("background");
        }
        let named = arguments["window_id"].as_i64();
        let mut pid = application.pid;
        let mut before = Vec::new();
        if let (Some(pid), true) = (pid, acts || (tool.target == Target::Window && named.is_none())) {
            before = timing::stage(Stage::WindowsBefore, self.windows(pid, &arguments)).await?;
        }
        if tool.target == Target::Window && named.is_none() && before.is_empty() {
            let opened = self.open(application, &arguments).await?;
            (pid, before) = (Some(opened.0), opened.1);
        }
        let pid = pid.ok_or_else(|| {
            failed(format!("{} is not running. Open it with get_window_state.", application.name))
        })?;
        arguments["pid"] = json!(pid);
        if let Some(call) = call {
            call.uses(pid, before.clone());
        }
        if acts {
            let session = arguments["session"].as_str().expect("session set by call");
            let window = named
                .or_else(|| self.views.lock().unwrap().window(session, pid, arguments["element_token"].as_str()?))
                .or_else(|| before.first().map(|w| w.id));
            if let (Some(call), Some(id)) = (call, window)
                && before.iter().any(|w| w.id == id && w.on_screen)
                && !self.places.holds(id)
            {
                call.show(application, pid, id, false);
            }
            // What the action did shows in the picture, so every action
            // returns one unless the model wants none.
            let every = self.pictures.load(Ordering::Relaxed) || pictured(application, call);
            let picture = take_picture(&mut arguments).or(every.then_some(true));
            return self.act(tool, pid, before, &arguments, window, picture, call.map(|c| (c, application)), check).await;
        }
        if tool.name == CLOSEUP {
            let session = arguments["session"].as_str().expect("session set by call");
            let window = named.expect("closeup names its window");
            return self.closeup(session, pid, window, &arguments).await;
        }
        let mut content = Vec::new();
        let first = tool.name == "get_window_state" && named.is_none() && !before.is_empty();
        if first {
            arguments["window_id"] = json!(before[0].id);
        }
        let automatic = tool.name == "get_window_state" && observation::prepare_read(&mut arguments);
        // A canvas application's window, and any window under full control,
        // is read with its picture in one call.
        let canvas = pictured(application, call);
        let every = self.pictures.load(Ordering::Relaxed);
        let wanted = take_picture(&mut arguments);
        let refused = wanted == Some(false);
        if automatic && (canvas || every) && !refused && !self.blind.load(Ordering::Relaxed) {
            observation::with_picture(&mut arguments);
        }
        if wanted == Some(true) && let Some(window) = arguments["window_id"].as_i64() {
            let session = arguments["session"].as_str().unwrap_or_default();
            if self.blind.load(Ordering::Relaxed) {
                content.push(text(
                    "A picture needs Screen Recording access in Plugins > Computer use.",
                ));
            } else {
                // A picture of any window is available on request: the
                // accessibility tree can miss or misplace what is drawn.
                self.failures
                    .lock()
                    .unwrap()
                    .take_picture(session, pid, window);
                observation::with_picture(&mut arguments);
            }
        }
        // bring_to_front is a process command, not a step. It needs the same
        // last-moment check as clicks and gestures.
        let mut answer = self.driver_checked(tool.name, &arguments, check).await?;
        if first {
            // A tip over a window is a window of its own, without a title and
            // with nothing to press. A dialog has buttons, so it is read.
            if windows::behind_a_tip(&before, &answer) && !observation::canvas_app(&application.name) {
                let mut behind = arguments.clone();
                behind["window_id"] = json!(before[1].id);
                if let Ok(read) = self.driver_checked(tool.name, &behind, check).await
                    && read["structuredContent"]["element_count"].as_u64() > Some(0)
                {
                    before.swap(0, 1);
                    (arguments, answer) = (behind, read);
                }
            }
            let (front, others) = (&before[0], &before[1..]);
            let mut place = format!("{}: pid {pid}, window_id {}.", application.name, windows::named([front]));
            if !others.is_empty() {
                place.push_str(&format!(" Other windows: {}.", windows::named(others)));
            }
            content.insert(0, text(&place));
        }
        content.append(&mut self.content(arguments["session"].as_str().unwrap_or_default(), &answer).await?);
        if let Some(call) = call {
            let state = &answer["structuredContent"];
            if tool.name == "get_window_state" && state["pid"] == pid
                && state["window_id"] == arguments["window_id"] && state["on_current_space"] != false
                && let Some(id) = state["window_id"].as_i64()
                && !self.places.holds(id)
            {
                // The window the person changed may be closed by now; reading
                // it again is then impossible, and another one has to do.
                if let Some((pid, window)) = call.unread_window().filter(|unread| *unread != (pid, id))
                    && let Ok(listed) = self.driver("list_windows", &json!({ "session": arguments["session"], "pid": pid })).await
                    && listed["isError"] != true
                    && listed["structuredContent"]["windows"].as_array()
                        .is_some_and(|windows| windows.iter().all(|row| row["window_id"] != window))
                {
                    call.window_closed(pid, window);
                }
                call.show(application, pid, id, arguments["since"].is_null() && arguments["query"].is_null());
            } else if tool.name == "list_windows" {
                let listed = windows::listed(&answer);
                if let Some(w) = listed.first().filter(|w| w.on_screen) {
                    call.show(application, pid, w.id, false);
                }
                call.uses(pid, listed);
            }
        }
        if automatic {
            let state = &answer["structuredContent"];
            if answer["isError"] != true
                && state["pid"] == pid
                && let Some(window) = state["window_id"].as_i64()
            {
                let session = arguments["session"].as_str().unwrap_or_default();
                self.failures.lock().unwrap().read(session, pid, window, observation::sparse(state));
            }
            if !refused {
                self.complete_visual_read(&arguments, &answer, &mut content).await?;
            }
        }
        Ok(content)
    }

    /// Visual fallback is decided here, never by the model. Keep the AX rows
    /// and their tokens. A missing permission only matters on this path.
    async fn complete_visual_read(
        &self,
        arguments: &Value,
        answer: &Value,
        content: &mut Vec<Value>,
    ) -> Result<(), HarnessError> {
        let Some(picture) = observation::canvas_read(arguments, answer) else { return Ok(()) };
        if self.blind.load(Ordering::Relaxed) {
            content.push(text("This visual surface needs Screen Recording access in Plugins > Computer use."));
        } else {
            match self.driver("get_window_state", &picture).await {
                Ok(frame) => content.append(&mut self.content(picture["session"].as_str().unwrap_or_default(), &frame).await?),
                Err(error) => content.push(text(&format!("No fresh visual evidence: {error}"))),
            }
        }
        Ok(())
    }

    /// Run one or more actions, then read what they changed, also when one of
    /// them failed. `picture` says whether that read has a picture; `None`
    /// leaves it to the action: one that was aimed by position has. `window` is
    /// the one it acts in, also when the call names only an element.
    async fn act(
        &self,
        tool: &Tool,
        pid: i64,
        before: Vec<Window>,
        arguments: &Value,
        window: Option<i64>,
        picture: Option<bool>,
        live: Option<(&live::Call, &Application)>,
        check: Option<&InputCheck<'_>>,
    ) -> Result<Vec<Value>, HarnessError> {
        let session = arguments["session"].as_str().expect("session set by call");
        let named = arguments["window_id"].as_i64();
        // Asked for without a viewer too: a Live View that opens later starts
        // with the last aim.
        let aims = window.filter(|_| live.is_some());
        if let Some(window) = named.or(before.first().map(|window| window.id)) {
            self.off_the_edge(tool.name, arguments, window)?;
        }
        if tool.name == GESTURE {
            let window = named.expect("gesture names its window");
            return self.gesture(session, pid, window, arguments, picture != Some(false), check).await;
        }
        if tool.name == DRAW {
            let window = named.expect("draw names its window");
            return self.draw(session, pid, window, arguments, picture != Some(false), check).await;
        }
        if tool.name == STEPS
            && let Some((steps, looks)) = looked(&arguments["steps"])?
        {
            return self
                .checked_steps(pid, &before, arguments, steps, looks, aims, picture != Some(false), check)
                .await;
        }
        if tool.name == STEPS && interrupt::asked() {
            return Ok(vec![text(&format!("None of the steps ran: {MESSAGE_WAITS}"))]);
        }
        let (answer, by_pixel) = if tool.name == STEPS {
            let place = Place { pid, window: named, windows: &before };
            let steps = steps::confined(&arguments["steps"], &place)?;
            let by_pixel = steps.as_array().into_iter().flatten().any(|step| steps::by_pixel(&step["args"]));
            // The driver propagates this default only to tools that support it.
            let mut batch = json!({
                "session": session, "pid": pid, "steps": steps,
                "delivery_mode": "background", "foreground_fallback": false,
            });
            if let Some(window) = named.or(before.first().map(|window| window.id)) {
                batch["window_id"] = json!(window);
            }
            (self.answer_aimed(STEPS, &batch, aims, check).await?, by_pixel)
        } else {
            (self.answer_aimed(tool.name, arguments, aims, check).await?, steps::by_pixel(arguments))
        };
        if let Some((call, _)) = live {
            call.point(&answer["dsh_pointer"]);
        }
        // Before the read after the action replaces the picture it was aimed
        // by.
        let aimed = self.shown.lock().unwrap().aimed(
            session,
            tool.name,
            arguments,
            named.or(before.first().map(|window| window.id)),
        );
        // Harness errors carry only text. Do not capture, decode and store a
        // picture that would be discarded, or duplicate a driver recovery read.
        let failed_action = answer["isError"] == true;
        let tried = named
            .or_else(|| {
                self.views.lock().unwrap().window(
                    session,
                    pid,
                    arguments["element_token"].as_str()?,
                )
            })
            .or_else(|| last_window(&answer));
        // Wrong arguments say nothing about whether input arrives there.
        let wrong = [INVALID_BATCH, NO_SUCH_OPTION].iter().any(|code| answer["structuredContent"]["code"] == *code);
        let failures = tried.filter(|_| !wrong).map(|window| {
            self.failures
                .lock()
                .unwrap()
                .record(session, pid, window, failed_action)
        });
        let mut content = if failed_action {
            let mut message = joined(answer["content"].as_array().map_or(&[], Vec::as_slice));
            if let Some(window) = tried {
                message.push_str(&self.prompt_place(window, &message).await);
            }
            if let (Some(window), Some(PICTURE_AFTER..)) = (tried, failures) {
                message.push_str(&format!(
                    "\n{PICTURE_AFTER} actions in a row failed in window {window}. Read it with get_window_state and picture: true, and look before trying again."
                ));
            }
            if answer["structuredContent"]["observation"]["ok"] == true {
                return Err(failed(message));
            }
            vec![text(&message)]
        } else {
            let mut content = self.content(session, &answer).await?;
            for block in &mut content {
                if let Some(said) = block["text"].as_str() {
                    block["text"] = json!(outcome::without_guess(said));
                }
            }
            content.extend(aimed.iter().map(|line| text(line)));
            content
        };
        if interrupt::now() {
            return Err(failed(joined(&content)));
        }
        if answer["structuredContent"]["stopped"] == true {
            content.push(text(&format!("The rest did not run: {MESSAGE_WAITS}")));
        }
        let after = timing::stage(Stage::WindowsAfter, self.windows(pid, arguments)).await.unwrap_or_default();
        if interrupt::now() {
            return Err(failed(joined(&content)));
        }
        let mut observed = Observed {
            result: Some(&answer["structuredContent"]),
            closed: !after.is_empty()
                && before.iter().any(|known| !after.iter().any(|window| window.id == known.id)),
            reframed: tried.and_then(|id| {
                let of = |windows: &[Window]| windows.iter().find(|window| window.id == id)?.bounds;
                windows::reframed(id, of(&before)?, of(&after)?)
            }),
            ..Observed::default()
        };
        if observation::verified(tool.name, arguments, &answer, &before, &after) {
            // The tree need not be walked again, but the picture is cheap.
            let window = tried.or_else(|| after.first().map(|window| window.id));
            let seen = match window.filter(|_| picture == Some(true) && !self.blind.load(Ordering::Relaxed)) {
                Some(window) => self.show(session, pid, window, &mut observed).await?,
                None => Vec::new(),
            };
            content.insert(0, text(&observed.line()));
            content.push(text(if tool.name == STEPS {
                "Final check passed. No new snapshot; read again only if you need fresh controls."
            } else {
                "Value confirmed. No new snapshot; read again only if you need fresh controls."
            }));
            content.extend(seen);
            content.extend(batch_hint(&answer));
            return Ok(content);
        }
        let new: Vec<&Window> = after
            .iter()
            .filter(|window| window.on_screen && !before.iter().any(|known| known.id == window.id))
            .collect();
        if !new.is_empty() {
            observed.opened = Some(windows::named(new.iter().copied()));
        }
        let state;
        let window = new
            .first()
            .copied()
            .or_else(|| after.iter().find(|window| Some(window.id) == tried))
            .or_else(|| after.first());
        // The desktop and the Dock hold many icons, and a press leaves them as
        // they are: what was read of them is read again, and nothing else.
        observed.place = window.is_some_and(|window| self.places.holds(window.id));
        let again = window.and_then(|window| {
            let views = self.views.lock().unwrap();
            if observed.place { views.same(session, pid, window.id) } else { Some(views.again(session, pid, window.id)) }
        });
        match window.zip(again) {
            Some((window, mut read)) => {
                if window.on_screen && !observed.place && let Some((call, application)) = live {
                    call.show(application, pid, window.id, false);
                }
                // An unverified pixel action still needs a visible result with
                // pictures off; a fresh dialog then gets its own AX-first
                // decision. An error can carry no picture.
                let shows = picture.unwrap_or(by_pixel && new.is_empty())
                    && !failed_action
                    && window.on_screen
                    && !self.blind.load(Ordering::Relaxed);
                read["include_screenshot"] = json!(shows);
                if shows {
                    observation::with_picture(&mut read);
                }
                let read_now = self.driver("get_window_state", &read).await;
                if interrupt::now() {
                    return Err(failed(joined(&content)));
                }
                content.push(text(&format!("Window {} now:", window.id)));
                match read_now {
                    Ok(read_now) => {
                        state = read_now;
                        observed.state = Some(&state["structuredContent"]);
                        if let Some(picture) = picture_in(&state) {
                            observed.picture = self.difference(session, window.id, picture).await;
                        }
                        content.append(&mut self.content(session, &state).await?);
                        if !shows && picture != Some(false) && !failed_action && window.on_screen {
                            self.complete_visual_read(&read, &state, &mut content).await?;
                        }
                    }
                    Err(error) => content.push(text(&error.to_string())),
                }
            }
            None if observed.place => {}
            None if live.is_some_and(|(_, app)| app.bundle_id.as_deref() == Some(CONTROL_CENTER)) => {
                content.push(text("Control Center closed, as it does when another window is clicked. get_window_state with its app name opens it again."));
            }
            None => content.push(text("The application has no window now.")),
        }
        // Without this the next call would only look.
        if picture == Some(false)
            && self.pictures.load(Ordering::Relaxed)
            && observed.picture.is_none()
            && !observed.place
            && observed.unchanged()
            && observed.confirmed().is_none()
            && !failed_action
            && !self.blind.load(Ordering::Relaxed)
            && let Some(window) = window.filter(|window| window.on_screen)
        {
            content.extend(self.show(session, pid, window.id, &mut observed).await?);
        }
        if observed.unchanged() && !observed.place {
            timing::unchanged();
        }
        // A failed action keeps its error first.
        if !failed_action {
            let keyed = ["press_key", "hotkey"].contains(&tool.name) || tool.name == STEPS && {
                let steps = arguments["steps"].as_array().into_iter().flatten();
                steps.last().is_some_and(|step| ["press_key", "hotkey"].iter().any(|name| step["tool"] == *name))
            };
            let unseen = observed.unchanged() && observed.confirmed().is_none();
            let line = match keyed && unseen && arguments["delivery_mode"] != "foreground" {
                true => format!("{} {}", observed.line(), outcome::NO_KEY_SEEN),
                false => observed.line(),
            };
            content.insert(0, text(&line));
            content.extend(batch_hint(&answer));
        } else if observed.opened.is_some() {
            content.insert(1, text(&observed.line()));
        }
        if failed_action {
            return Err(failed(joined(&content)));
        }
        Ok(content)
    }

    /// Refuse a background press that would start a resize of `window`: it is
    /// the person's window, and what was meant was a drag of what it shows.
    fn off_the_edge(&self, tool: &str, arguments: &Value, window: i64) -> Result<(), HarnessError> {
        let Some(frame) = self.frames.lock().unwrap().get(&window).copied() else {
            return Ok(());
        };
        let check = |tool: &str, arguments: &Value, step: &str| {
            let on_edge = |(x, y): (f64, f64)| Some((x, y, frame.resizes(x, y)?));
            match drag_starts(tool, arguments).into_iter().find_map(on_edge) {
                None => Ok(()),
                Some((x, y, edge)) => Err(failed(format!(
                    "{step}Nothing was sent: a drag from ({x:.0}, {y:.0}) would take the edge of window {window} and resize it. Start at least {edge:.0} pixels from every edge, or use delivery_mode foreground when the window is to be resized."
                ))),
            }
        };
        if tool != STEPS {
            return check(tool, arguments, "");
        }
        let steps = arguments["steps"].as_array().into_iter().flatten();
        steps.enumerate().try_for_each(|(index, step)| {
            check(step["tool"].as_str().unwrap_or_default(), &step["args"], &format!("Step {}: ", index + 1))
        })
    }

    /// What to say when `window` is not where its last picture was taken.
    async fn reframed(&self, window: i64, was: Option<[f64; 4]>) -> Option<String> {
        let was = was?.map(|side| side.round() as i64);
        let request = json!({ "method": "window_info", "windows": [window] });
        let info = self.helper.request(request).await.ok()?;
        let now = info["windows"][window.to_string()]["bounds"].as_array()?;
        let now: Option<Vec<i64>> = now.iter().map(|side| Some(side.as_f64()?.round() as i64)).collect();
        windows::reframed(window, was, now?.try_into().ok()?)
    }

    /// The windows of every application the chat may use without asking, and
    /// the names of the others that have windows. Their titles stay with the
    /// person until access is given. With `titled`, only the windows with
    /// that in their title. Then the same windows by themselves, for plugins.
    async fn windows_in_use(
        &self,
        session: &str,
        arguments: &Value,
        titled: Option<&str>,
    ) -> Result<(Vec<Value>, Vec<Value>), HarnessError> {
        let titled = titled.map(|name| (name, name.trim().to_lowercase()));
        // The call can be of another tool, whose arguments the list refuses.
        let mut request = json!({ "session": session });
        if let Some(on_screen) = arguments.get("on_screen_only") {
            request["on_screen_only"] = on_screen.clone();
        }
        let mut answer = self.driver("list_windows", &request).await?;
        let Value::Array(rows) = answer["structuredContent"]["windows"].take() else {
            return Err(failed("The windows could not be listed.".into()));
        };
        let mut processes: Vec<(i64, Vec<Value>)> = Vec::new();
        for row in rows {
            let Some(pid) = row["pid"].as_i64() else { continue };
            match processes.iter_mut().find(|(known, _)| *known == pid) {
                Some((_, windows)) => windows.push(row),
                None => processes.push((pid, vec![row])),
            }
        }
        let (mut lines, mut others, mut allowed) = (Vec::new(), Vec::new(), Vec::new());
        for (pid, rows) in processes {
            let mut windows = windows::listed(&json!({ "structuredContent": { "windows": rows } }));
            if windows.is_empty() {
                continue;
            }
            let known = self.helper.request(json!({ "method": "application", "pid": pid })).await;
            // A process that just ended, or one that is no application.
            let Ok(known) = known else { continue };
            let application = Application::from_helper(&known);
            if refuse_itself(&application).is_err() {
                continue;
            }
            if self.access.during(session, &application, async { Ok(()) }).await.is_ok() {
                if let Some((_, title)) = &titled {
                    windows.retain(|window| window.title.to_lowercase().contains(title));
                    if windows.is_empty() {
                        continue;
                    }
                }
                lines.push(format!(
                    "{}: pid {pid}. Windows: {}.",
                    application.name,
                    windows::named(&windows)
                ));
                if let Value::Array(rows) = windows::described(&application, Some(pid), &windows)["windows"].take() {
                    allowed.extend(rows);
                }
            } else if !self.access.denied(session, &application) && !others.contains(&application.name) {
                others.push(application.name);
            }
        }
        match (&titled, lines.is_empty()) {
            (Some((name, _)), true) => lines.push(format!(
                "No application is called {name}, and no window this chat may read has that in its title."
            )),
            (Some((name, _)), false) => {
                lines.insert(0, format!("No application is called {name}. These windows have that in their title:"));
            }
            (None, true) => lines.push("This chat uses no application with a window yet.".into()),
            (None, false) => {}
        }
        if !others.is_empty() {
            lines.push(format!(
                "Also open, and usable once the person allows it: {}. Name one with app.",
                others.join(", ")
            ));
        }
        Ok((vec![text(&lines.join("\n"))], allowed))
    }

    /// The application's windows, the one in front first.
    async fn windows(&self, pid: i64, arguments: &Value) -> Result<Vec<Window>, HarnessError> {
        let request = json!({ "session": arguments["session"], "pid": pid });
        Ok(windows::listed_with(&self.driver("list_windows", &request).await?, arguments["window_id"].as_i64()))
    }

    /// Open an application in the background and wait for its window.
    async fn open(
        &self,
        application: &Application,
        arguments: &Value,
    ) -> Result<(i64, Vec<Window>), HarnessError> {
        let mut request = json!({ "session": arguments["session"], "name": opened_by(application) });
        let is = |bundle: &str| application.bundle_id.as_deref() == Some(bundle);
        if is(FINDER) {
            // Opening Finder itself shows no window; the home folder does.
            request["urls"] = json!(["~"]);
        }
        let running = application.pid.is_some() && !is(CONTROL_CENTER);
        let answer = self.driver("launch_app", &request).await?;
        let none = || {
            failed(if is(CONTROL_CENTER) {
                format!("{} closed before it could be read, as it does when another window is clicked. Read it again.", application.name)
            } else if running {
                format!("{} is running but has no window open. Open one with launch_app and urls: a page in a browser, a file in another application.", application.name)
            } else {
                format!("{} opened without a window. It may still be starting: read it again in a moment.", application.name)
            })
        };
        let pid = answer["structuredContent"]["pid"].as_i64().ok_or_else(none)?;
        let opened = self.helper.request(json!({ "method": "application", "pid": pid })).await.map_err(failed)?;
        if Application::from_helper(&opened).id() != application.id() {
            return Err(failed(format!("{} opened another application.", application.name)));
        }
        let started = Instant::now();
        loop {
            let windows = self.windows(pid, arguments).await?;
            if !windows.is_empty() {
                return Ok((pid, windows));
            }
            if started.elapsed() >= if running { REOPENING } else { OPENING } {
                return Err(none());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The window of an application that was just opened, read as the agent
    /// would read it next. Empty when it shows none soon.
    async fn first_look(
        &self,
        application: &Application,
        pid: i64,
        before: Option<Vec<Window>>,
        arguments: &Value,
        call: Option<&live::Call>,
    ) -> Vec<Value> {
        let owner = self.helper.request(json!({ "method": "application", "pid": pid })).await;
        let Ok(opened) = owner.map(|owner| Application::from_helper(&owner)) else { return Vec::new() };
        if opened.id() != application.id() {
            return Vec::new();
        }
        let titles = |windows: &[Window]| {
            windows.iter().map(|window| (window.id, window.title.clone())).collect::<Vec<_>>()
        };
        let (started, before) = (Instant::now(), before.map(|windows| titles(&windows)));
        let longest = if before.is_some() { SHOWING } else { REOPENING };
        loop {
            let Ok(now) = self.windows(pid, arguments).await else { return Vec::new() };
            let late = started.elapsed() >= longest || interrupt::asked();
            if now.is_empty() && late {
                return Vec::new();
            }
            if late || !now.is_empty() && before.as_ref().is_none_or(|before| *before != titles(&now)) {
                break;
            }
            interrupt::sleep(Duration::from_millis(100)).await;
        }
        let read = catalog::tool("get_window_state").expect("a tool of the catalog");
        let request = json!({ "session": arguments["session"] });
        Box::pin(self.reach(read, &opened, request, call, None)).await.unwrap_or_default()
    }

    /// AX-only work does not require Screen Recording permission.
    async fn check_permissions(&self) -> Result<(), HarnessError> {
        if self.permitted.load(Ordering::Relaxed) {
            return Ok(());
        }
        let status = self.helper.once(&["permissions"]).await.map_err(failed)?;
        let screen = status["screenRecording"] == true;
        let required = |permission| {
            HarnessError::harness(
                format!(
                    "macOS does not let DSH use {permission} yet. Ask the user to open Plugins > Computer use in DSH and allow it there. Do not retry before they say it is done."
                ),
                PERMISSION_REQUIRED,
            )
        };
        if status["accessibility"] != true {
            return Err(required("Accessibility"));
        }
        self.permitted.store(screen, Ordering::Relaxed);
        if self.blind.swap(!screen, Ordering::Relaxed) && screen {
            // macOS keeps a denied answer for the life of a process, so a
            // helper that runs still could not take a picture.
            self.helper.stop().await;
        }
        Ok(())
    }

    /// Fill in the process of a call that names only an element or a window
    /// this chat has read: the read knows it.
    fn name_process(&self, tool: &Tool, session: &str, arguments: &mut Value) -> Result<(), HarnessError> {
        if !arguments["pid"].is_null() || !arguments["app"].is_null() {
            return Ok(());
        }
        let steps = arguments["steps"].as_array().into_iter().flatten();
        let token = std::iter::once(&*arguments)
            .chain(steps.map(|step| &step["args"]))
            .find_map(|arguments| arguments["element_token"].as_str());
        let window = arguments["window_id"].as_i64();
        let Some((pid, of)) = self.views.lock().unwrap().owner(session, token, window) else {
            return match token {
                Some(token) => Err(dsh_core_tools::units::u022b::tool_args_error(&[format!(
                    "element_token {token} is not from a window this chat has read: read the window again"
                )])),
                None => Ok(()),
            };
        };
        arguments["pid"] = json!(pid);
        // A batch without a window may go on in one that a step opens.
        if window.is_none() && tool.name != STEPS {
            arguments["window_id"] = json!(of);
        }
        Ok(())
    }

    async fn resolve(&self, tool: &Tool, arguments: &Value) -> Result<Application, HarnessError> {
        let mut request = json!({ "method": "application" });
        match (tool.target, arguments["app"].as_str(), arguments["pid"].as_i64()) {
            (Target::Installed, Some(app), _) | (Target::Running, Some(app), None) => {
                request["name"] = json!(app);
            }
            // The process is exact, so it decides when the model names both.
            (Target::Process | Target::Running | Target::Window, _, Some(pid)) => {
                request["pid"] = json!(pid);
                request["windowId"] = arguments["window_id"].clone();
            }
            // The helper answers with the application the window belongs to.
            (Target::Window, Some(app), None) => {
                request["name"] = json!(app);
                request["windowId"] = arguments["window_id"].clone();
            }
            _ => {
                return Err(dsh_core_tools::units::u022b::tool_args_error(&[
                    match tool.target {
                        Target::Process => "pass pid".to_owned(),
                        _ => "pass either app or pid".to_owned(),
                    },
                ]));
            }
        }
        let answer = timing::stage(Stage::FindApp, self.helper.request(request))
            .await
            .map_err(failed)?;
        Ok(Application::from_helper(&answer))
    }

    /// The application a call was allowed for, looked up again when time has
    /// passed: the user can take a while to answer, and a process ID can then
    /// belong to something else.
    async fn still(
        &self,
        tool: &Tool,
        arguments: &Value,
        application: &Application,
        looked_up: Instant,
    ) -> Result<Application, HarnessError> {
        if looked_up.elapsed() < FRESH {
            return Ok(application.clone());
        }
        self.resolve(tool, arguments).await
    }

    async fn icon(&self, application: &Application) -> Option<String> {
        let path = application.path.as_deref()?;
        let icons = self.helper.once(&["icons", path]).await.ok()?;
        icons[path].as_str().map(str::to_owned)
    }

    /// [`Self::answer`], asking the helper where the agent aimed when a
    /// viewer shows the window.
    /// Run a batch with a `look` or a gesture, one step at a time: DSH checks
    /// the window's picture after each, waiting up to the look's time for it
    /// to hold, and stops at the first step or check that fails. The model
    /// gets one line a step, the pictures after the steps side by side, and
    /// the latest picture with its text.
    async fn checked_steps(
        &self,
        pid: i64,
        before: &[Window],
        arguments: &Value,
        steps: Value,
        looks: Vec<Option<looks::Look>>,
        aims: Option<i64>,
        shows: bool,
        check: Option<&InputCheck<'_>>,
    ) -> Result<Vec<Value>, HarnessError> {
        if looks.iter().any(Option::is_some) && self.blind.load(Ordering::Relaxed) {
            return Err(failed(
                "Checking a step's picture needs Screen Recording access in Plugins > Computer use.".into(),
            ));
        }
        let session = arguments["session"].as_str().expect("session set by call");
        let window = arguments["window_id"]
            .as_i64()
            .or(before.first().map(|window| window.id))
            .ok_or_else(|| {
                failed("A batch with look checks needs the window: name window_id.".into())
            })?;
        let place = Place {
            pid,
            window: Some(window),
            windows: before,
        };
        let steps = steps::confined(&steps, &place)?;
        let steps = steps.as_array().cloned().unwrap_or_default();
        let total = steps.len();
        let checks = looks.iter().any(Option::is_some);
        let was = self.frames.lock().unwrap().get(&window).and_then(|frame| frame.bounds);
        let mut lines = Vec::new();
        let mut pictures: Vec<Vec<u8>> = Vec::new();
        let mut failure = None;
        let mut stopped = None;
        for (index, (step, look)) in steps.into_iter().zip(looks).enumerate() {
            let number = index + 1;
            let step_reads = !step["read"].is_null();
            if interrupt::asked() {
                stopped = Some(number);
                break;
            }
            let earlier = match &look {
                Some(look) if look.changed => self.window_picture(session, pid, window).await,
                _ => None,
            };
            let batch = |step: Value| json!({
                "session": session, "pid": pid, "window_id": window, "steps": [step],
                "delivery_mode": "background", "foreground_fallback": false,
            });
            let answer = if step["tool"] == GESTURE {
                // The driver has no gestures: it checks around this one.
                let before = &step["wait_for"];
                if !before.is_null() {
                    let waits = batch(json!({ "wait_for": before }));
                    let answer = self.answer_aimed(STEPS, &waits, aims, check).await?;
                    if answer["isError"] == true {
                        let said = joined(answer["content"].as_array().map_or(&[], Vec::as_slice));
                        failure = Some(format!("Step {number} failed: {said}"));
                        break;
                    }
                }
                if let Err(error) = self.send_gesture(session, pid, window, &step["args"], check).await {
                    failure = Some(format!("Step {number} failed: {}", error.message));
                    stopped = interrupt::now().then_some(number + 1);
                    break;
                }
                match &step["expect"] {
                    Value::Null => Value::Null,
                    after => {
                        let checks = batch(json!({ "expect": after }));
                        self.answer_aimed(STEPS, &checks, aims, check).await?
                    }
                }
            } else {
                self.answer_aimed(STEPS, &batch(step), aims, check).await?
            };
            if answer["isError"] == true {
                let mut said = joined(answer["content"].as_array().map_or(&[], Vec::as_slice));
                said.push_str(&self.prompt_place(window, &said).await);
                failure = Some(format!("Step {number} failed: {said}"));
                break;
            }
            if answer["structuredContent"]["stopped"] == true {
                let begun = answer["structuredContent"]["cut_short"].is_number();
                if begun {
                    lines.push(format!("Step {number}: stopped partway."));
                }
                stopped = Some(number + usize::from(begun));
                break;
            }
            if step_reads {
                lines.extend(answer["content"].as_array().into_iter().flatten().skip(1)
                    .filter_map(|block| block["text"].as_str().map(str::to_owned)));
            }
            if answer["structuredContent"]["steps"][0]["skipped"] == true {
                lines.push(format!("Step {number}: skipped, its if did not hold."));
                continue;
            }
            let Some(look) = look else {
                lines.push(format!("Step {number}: done, not checked."));
                continue;
            };
            let deadline = Instant::now() + look.wait;
            let verdict = loop {
                let Some(picture) = self.window_picture(session, pid, window).await else {
                    break Err(("no picture of the window could be taken".to_owned(), None));
                };
                let (checked, earlier, now) = (look.clone(), earlier.clone(), picture.clone());
                let verdict = tokio::task::spawn_blocking(move || {
                    looks::judge(&checked, earlier.as_deref(), &now)
                })
                .await
                .unwrap_or_else(|_| Err("the check stopped".into()));
                match verdict {
                    Ok(held) => break Ok((held, picture)),
                    Err(reason) if Instant::now() >= deadline || interrupt::now() => {
                        break Err((reason, Some(picture)));
                    }
                    Err(_) => interrupt::sleep(LOOK_POLL).await,
                }
            };
            match verdict {
                Ok((held, picture)) => {
                    lines.push(format!("Step {number}: {held}."));
                    pictures.push(picture);
                }
                Err((reason, picture)) => {
                    failure = Some(format!("Step {number}: its check failed: {reason}."));
                    pictures.extend(picture);
                    break;
                }
            }
        }
        self.failures
            .lock()
            .unwrap()
            .record(session, pid, window, failure.is_some());
        let mut summary = lines.join("\n");
        if interrupt::now() {
            if let Some(failure) = failure {
                summary.push_str(&format!("\n{failure}"));
            }
            if let Some(next) = stopped.filter(|next| *next <= total) {
                summary.push_str(&format!("\nSteps {next} to {total} did not run."));
            }
            return Err(failed(summary.trim_start().to_owned()));
        }
        match (&failure, stopped) {
            (None, Some(next)) => summary.push_str(&format!(
                "\nSteps {next} to {total} did not run: {MESSAGE_WAITS}"
            )),
            (Some(failure), _) => summary.push_str(&format!(
                "\n{failure} The batch stopped there; later steps did not run. Look at the picture before going on."
            )),
            (None, None) if !checks => summary.push_str(&format!("\nAll {total} steps ran.")),
            (None, None) => summary.push_str(&format!("\nAll {total} steps ran and their checks held.")),
        }
        let mut content = vec![text(summary.trim_start())];
        let mut observed = Observed { reframed: self.reframed(window, was).await, ..Observed::default() };
        if !shows || self.blind.load(Ordering::Relaxed) {
            content.insert(0, text(&observed.line()));
            return Ok(content);
        }
        let shots = pictures.clone();
        if let Some(sheet) = tokio::task::spawn_blocking(move || looks::strip(&shots))
            .await
            .ok()
            .flatten()
        {
            content.push(text("The window after each checked step, left to right:"));
            content.push(self.save_jpeg(sheet).await?);
        }
        let latest = match pictures.pop() {
            Some(picture) => Some(picture),
            None => self.window_picture(session, pid, window).await,
        };
        if let Some(picture) = latest {
            content.extend(self.present(session, window, picture, &mut observed).await?);
        }
        if observed.unchanged() {
            timing::unchanged();
        }
        content.insert(0, text(&observed.line()));
        Ok(content)
    }

    /// Make one system gesture, such as Mission Control or moving to the next
    /// Space. It acts on the whole Mac, so it asks for full control first.
    async fn system_gesture(
        &self,
        call: &live::Call,
        session: &str,
        arguments: &Value,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
        clock: &mut timing::Clock<'_>,
    ) -> Result<Vec<Value>, HarnessError> {
        let (request, name) = system_request(arguments).map_err(failed)?;
        self.check_system_input()?;
        self.check_permissions().await?;
        self.whole_mac(
            call,
            session,
            &format!("Press {name} for the whole Mac"),
            agent,
            exec,
        )
        .await?;
        let _foreground = live::ForegroundCall::begin(call);
        live::host_clear().await;
        clock.ready();
        interrupt::acting();
        let answer = self.helper.request_checked(request, || {
            call.ready_for_input()?;
            call.full().then_some(()).ok_or_else(expired_approval)
        }).await?.map_err(failed)?;
        if interrupt::now() {
            return Err(failed(format!("{name} was sent; its effect was not checked.")));
        }
        // Mission Control and Spaces animate before they settle.
        interrupt::sleep(Duration::from_millis(400)).await;
        let changed = answer["changed"] == true;
        let message = match (arguments["gesture"].is_string(), changed) {
            (true, true) => format!(
                "Made {name}: the screen changed. Read or list the windows to see it; the Dock's gestures close when you make the same one again."
            ),
            (true, false) => format!(
                "Sent {name}, but the screen did not change: it may not be available on this Mac, or there is no Space that way."
            ),
            (false, true) => format!(
                "Pressed {name}: the screen changed. Read the window in front to see what opened."
            ),
            (false, false) => format!(
                "Pressed {name}; the screen did not change. Some keys show nothing, such as media keys; check the result another way if it matters."
            ),
        };
        Ok(vec![text(&message)])
    }

    /// Ask for full control of the chat, unless it has it, for an action
    /// that reaches beyond one window.
    async fn whole_mac(
        &self,
        call: &live::Call,
        session: &str,
        reason: &str,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
    ) -> Result<(), HarnessError> {
        if live::full_control(session) {
            return Ok(());
        }
        confirm_full_control(reason, |question| self.host.ask(agent, exec, question)).await?;
        call.ready_for_input()?;
        call.grant_full(Instant::now());
        call.full().then_some(()).ok_or_else(expired_approval)
    }

    /// For a gesture whose events reach other windows: check their
    /// applications may be used. With the real pointer, then ask for full
    /// control, so one answer covers the drag. Nothing for a gesture in one window.
    async fn reach_across(
        &self,
        call: &live::Call,
        session: &str,
        arguments: &Value,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
    ) -> Result<Vec<Destination>, HarnessError> {
        let mut others = gestures::windows(&arguments["events"]);
        others.retain(|id| arguments["window_id"].as_i64() != Some(*id));
        if others.is_empty() {
            return Ok(Vec::new());
        }
        let mut destinations = Vec::new();
        for window in others {
            let app = self.destination(window).await?;
            call.authorize(&app)?;
            let generation = self.access.generation(session, &app)?;
            destinations.push(Destination { window, app, generation });
        }
        // In the background the drag goes from window to window without the
        // real pointer. Both applications may be used.
        if arguments["delivery_mode"] != "foreground" {
            for target in &destinations {
                if !call.full() && !self.access.permitted(session, &target.app) {
                    return Err(failed(format!("Read {} with get_window_state first, so that the person can allow it.", target.app.name)));
                }
            }
            return Ok(destinations);
        }
        let names = destinations.iter().map(|d| d.app.name.as_str()).collect::<Vec<_>>();
        if !call.full() {
            let reason = format!("Drag into {}", names.join(", "));
            confirm_full_control(&reason, |question| self.host.ask(agent, exec, question)).await?;
            self.verify_destinations(session, &destinations).await?;
            call.ready_for_input()?;
            call.grant_full(Instant::now());
        }
        if !call.full() { return Err(expired_approval()); }
        Ok(destinations)
    }

    async fn destination(&self, window: i64) -> Result<Application, HarnessError> {
        let reply = self.helper.request(json!({"method":"application", "windowId":window}))
            .await.map_err(failed)?;
        let app = Application::from_helper(&reply);
        if !app.lasting() || !app.pid.is_some_and(|pid| pid > 0) || app.name.trim().is_empty() {
            return Err(failed(format!("Cannot identify the application owning window {window}.")));
        }
        refuse_itself(&app)?;
        Ok(app)
    }

    async fn verify_destinations(&self, session: &str, targets: &[Destination]) -> Result<(), HarnessError> {
        for target in targets {
            let current = self.destination(target.window).await?;
            if current.id() != target.app.id() || current.pid != target.app.pid
                || self.access.generation(session, &current)? != target.generation
            {
                return Err(expired_approval());
            }
        }
        Ok(())
    }

    /// Resolves when the approval that a running gesture needs is gone.
    async fn withdrawn(&self, check: Option<&InputCheck<'_>>) -> HarnessError {
        let Some(guard) = check else { return std::future::pending().await };
        loop {
            tokio::time::sleep(APPROVAL_LOOK).await;
            if let Err(error) = guard.validate(&self.access, Instant::now()) {
                return error;
            }
        }
    }

    async fn check_aim(&self, aimed: &[(i64, f64, f64)]) -> Result<(), HarnessError> {
        if aimed.is_empty() { return Ok(()); }
        let points: Vec<_> = aimed.iter().map(|(_, x, y)| json!([x, y])).collect();
        let windows: Vec<_> = aimed.iter().map(|(id, ..)| id).collect();
        let info = self.helper.request(json!({"method":"window_info", "windows":windows, "points":points}))
            .await.map_err(failed)?;
        for (index, (id, x, y)) in aimed.iter().enumerate() {
            if info["top"][index].as_i64() != Some(*id) {
                return Err(failed(format!(
                    "Another window covers window {id} at ({x:.0}, {y:.0}) on screen. Park both windows, bring window {id} forward or move what covers it, then read it again."
                )));
            }
        }
        Ok(())
    }

    /// Send a gesture, then look at the window.
    async fn gesture(
        &self,
        session: &str,
        pid: i64,
        window: i64,
        arguments: &Value,
        shows: bool,
        check: Option<&InputCheck<'_>>,
    ) -> Result<Vec<Value>, HarnessError> {
        let was = self.frames.lock().unwrap().get(&window).and_then(|frame| frame.bounds);
        self.send_gesture(session, pid, window, arguments, check).await?;
        let mut content = vec![text("Sent the gesture. Anything still held was released.")];
        if let Some(other) = gestures::windows(&arguments["events"]).into_iter().find(|id| *id != window) {
            content.push(text(&format!("Read window {other} to see whether it took the drop.")));
        }
        let mut observed = Observed { reframed: self.reframed(window, was).await, ..Observed::default() };
        if shows {
            interrupt::sleep(Duration::from_millis(150)).await;
            content.extend(self.show(session, pid, window, &mut observed).await?);
        }
        if observed.unchanged() {
            timing::unchanged();
        }
        content.insert(0, text(&observed.line()));
        Ok(content)
    }

    /// Send a gesture's events through the helper's input stream: to one
    /// window, or with the real pointer across the screen region its
    /// windows cover. Then release whatever is still held. A gesture across
    /// windows was allowed in `call`.
    async fn send_gesture(
        &self,
        session: &str,
        pid: i64,
        window: i64,
        arguments: &Value,
        check: Option<&InputCheck<'_>>,
    ) -> Result<(), HarnessError> {
        let events = &arguments["events"];
        let foreground = arguments["delivery_mode"] == "foreground";
        let unread = |id: i64| {
            failed(format!(
                "Read window {id} with get_window_state first: gesture positions are pixels of its latest picture."
            ))
        };
        let frames = self.frames.lock().unwrap().clone();
        let own = *frames.get(&window).ok_or_else(|| unread(window))?;
        let mut others = gestures::windows(events);
        others.retain(|id| *id != window);
        let mut aimed = Vec::new();
        let mut layout = None;
        let args_error =
            |violation: String| dsh_core_tools::units::u022b::tool_args_error(&[violation]);
        let (stream, pieces) = if others.is_empty() {
            let stream = json!({
                "method": "stream", "agent": true, "foreground": foreground,
                "pid": pid, "window_id": window, "session": session,
            });
            let pieces =
                gestures::plan_in(events, own.picture, &mut |_, x, y| gestures::inside(own.picture, x, y));
            (stream, pieces.map_err(args_error)?)
        } else {
            let mut covered = vec![(window, own)];
            for id in &others {
                covered.push((*id, *frames.get(id).ok_or_else(|| unread(*id))?));
            }
            if !foreground {
                self.make_room(pid, window, &covered, events).await.map_err(args_error)?;
            }
            // Aim with where the windows are now, not where they were read.
            let ids: Vec<i64> = covered.iter().map(|(id, _)| *id).collect();
            let info = self
                .helper
                .request(json!({ "method": "window_info", "windows": ids }))
                .await
                .map_err(failed)?;
            layout = Some(info["windows"].clone());
            for (id, frame) in &mut covered {
                let now: Option<Vec<f64>> = info["windows"][id.to_string()]["bounds"]
                    .as_array()
                    .and_then(|bounds| bounds.iter().map(Value::as_f64).collect());
                let Some([x, y, w, h]) = now.and_then(|now| <[f64; 4]>::try_from(now).ok()) else {
                    return Err(failed(format!(
                        "Window {id} is not on screen now. List the windows again."
                    )));
                };
                if let Some([.., read_w, read_h]) = frame.bounds
                    && ((read_w - w).abs() > 2.0 || (read_h - h).abs() > 2.0)
                {
                    return Err(unread(*id));
                }
                frame.bounds = Some([x, y, w, h]);
            }
            let mut region: Option<[f64; 4]> = None;
            for (id, frame) in &covered {
                let [x, y, w, h] = frame.bounds.ok_or_else(|| unread(*id))?;
                region = Some(match region {
                    None => [x, y, x + w, y + h],
                    Some([left, top, right, bottom]) => {
                        [left.min(x), top.min(y), right.max(x + w), bottom.max(y + h)]
                    }
                });
            }
            let [left, top, right, bottom] = region.expect("at least the call's window");
            let (left, top, width, height, stream) = if foreground {
                let (width, height) = (right - left, bottom - top);
                let stream = json!({
                    "method": "stream", "agent": true, "foreground": true,
                    "region": [left, top, width, height],
                });
                (left, top, width, height, stream)
            } else {
                // The press is in the call's window; the drag leaves it.
                let [left, top, width, height] = covered[0].1.bounds.ok_or_else(|| unread(window))?;
                let stream = json!({
                    "method": "stream", "agent": true, "foreground": false,
                    "pid": pid, "window_id": window, "session": session, "into": others,
                });
                (left, top, width, height, stream)
            };
            let pieces = gestures::plan_in(events, (width, height), &mut |id, x, y| {
                let id = id.unwrap_or(window);
                let frame = covered
                    .iter()
                    .find(|(known, _)| *known == id)
                    .map(|(_, frame)| frame);
                let (sx, sy) = frame.ok_or("an unread window")?.on_screen(x, y)?;
                let at = ((sx - left) / width, (sy - top) / height);
                if !foreground {
                    // The call's own window may be covered.
                    if id != window {
                        aimed.push((id, sx, sy));
                    }
                    return Ok(at);
                }
                aimed.push((id, sx, sy));
                Ok((at.0.clamp(0.0, 1.0), at.1.clamp(0.0, 1.0)))
            });
            (stream, pieces.map_err(args_error)?)
        };
        // A window can move or become covered without changing its application
        // identity.
        self.check_aim(&aimed).await?;
        if let Some(guard) = check {
            self.verify_destinations(guard.session, guard.destinations).await?;
            if !guard.destinations.is_empty() {
                let source = self.destination(window).await?;
                if source.id() != guard.app.id() || source.pid != guard.app.pid {
                    return Err(expired_approval());
                }
            }
        }
        // The helper looks again at where the windows are, and what is on top
        // of them, before every part of the gesture.
        let mut stream = stream;
        if let Some(windows) = layout {
            stream["check"] = json!({ "windows": windows, "aim": aimed });
        }
        let events = gestures::paced(pieces);
        let total = events.iter().filter(|event| event["t"] != "wait").count();
        let played = self.play(stream, events, check).await?;
        if played.stopped {
            return Err(failed(format!(
                "The gesture ended after {} of its {total} small events. Anything held was released.",
                played.sent
            )));
        }
        if let Some(error) = played.error {
            let place = self.prompt_place(window, &error).await;
            return Err(failed(if error == "buttons_unavailable" {
                "This application takes no background mouse button presses from a gesture. Use delivery_mode foreground, or click or drag."
                    .into()
            } else {
                format!("The gesture stopped: {error}. Anything held was released.{place}")
            }));
        }
        Ok(())
    }

    /// Parked windows lie on top of each other. Before a background gesture
    /// from `window` into others, have the helper move those so that where the
    /// gesture ends in them is free. It moves no window that is not parked.
    async fn make_room(
        &self,
        pid: i64,
        window: i64,
        frames: &[(i64, Frame)],
        events: &Value,
    ) -> Result<(), String> {
        for (id, frame) in frames.iter().filter(|(id, _)| *id != window) {
            let last = events.as_array().into_iter().flatten().rev().find(|event| event["window_id"].as_i64() == Some(*id));
            let Some((x, y)) = last.and_then(|event| Some((event["x"].as_f64()?, event["y"].as_f64()?))) else { continue };
            let (x, y) = gestures::inside(frame.picture, x, y)?;
            let room = json!({ "method": "park", "action": "uncover", "pid": pid, "window_id": id, "beside": window, "x": x, "y": y });
            if self.helper.request(room).await.is_ok_and(|reply| reply["moved"] == true) {
                tokio::time::sleep(ROOM_SETTLES).await;
            }
        }
        Ok(())
    }

    /// Send `events` as one request of the input stream `stream` names, at
    /// their own pace, then close it: that lets go of every button and key
    /// still held.
    async fn play(
        &self,
        stream: Value,
        events: Vec<Value>,
        check: Option<&InputCheck<'_>>,
    ) -> Result<Played, HarnessError> {
        // Stop or a takeover can drop this call during a wait: the stream is
        // still closed then, so nothing stays held.
        let mut close = stream.clone();
        close.as_object_mut().expect("a stream").remove("check");
        let mut release = Release { helper: &self.helper, close: Some(close) };
        let mut request = stream;
        request["events"] = json!(events);
        interrupt::acting();
        let sent = self.helper.request_checked(request, || {
            check.map_or(Ok(()), |guard| guard.validate(&self.access, Instant::now()))
        });
        let sent = timing::stage(Stage::Action, async {
            tokio::select! {
                biased;
                sent = sent => sent,
                // Dropping the request ends the gesture.
                error = self.withdrawn(check) => Err(error),
            }
        }).await?;
        if let Some(mut close) = release.close.take() {
            close["close"] = json!(true);
            _ = self.helper.request(close).await;
        }
        Ok(match sent {
            Ok(answer) => Played {
                sent: answer["sent"].as_u64().unwrap_or_default() as usize,
                stopped: interrupt::now(),
                error: None,
                followed: draw::Followed::read(&answer),
            },
            Err(error) => Played { sent: 0, stopped: false, error: Some(error), followed: None },
        })
    }

    /// Where the prompt that `refusal` speaks of is in the picture of
    /// `window`, which does not show it. Empty when no prompt was in the way
    /// or none is over the window.
    async fn prompt_place(&self, window: i64, refusal: &str) -> String {
        if !refusal.contains(PROMPT) {
            return String::new();
        }
        let frame = self.frames.lock().unwrap().get(&window).copied();
        let request = json!({ "method": "window_info", "windows": [window], "prompts": true });
        let (Some(frame), Ok(info)) = (frame, self.helper.request(request).await) else {
            return String::new();
        };
        let sides = |value: &Value| -> Option<[f64; 4]> {
            let sides: Option<Vec<f64>> = value.as_array()?.iter().map(Value::as_f64).collect();
            sides?.try_into().ok()
        };
        let Some(bounds) = sides(&info["windows"][window.to_string()]["bounds"]) else {
            return String::new();
        };
        let prompts = info["prompts"].as_array().into_iter().flatten().filter_map(sides);
        let covered: Vec<String> = prompts
            .filter_map(|prompt| covers(prompt, bounds, frame.picture))
            .map(|[left, top, right, bottom]| {
                format!("x {left:.0} to {right:.0}, y {top:.0} to {bottom:.0}")
            })
            .collect();
        if covered.is_empty() {
            return String::new();
        }
        format!(
            " It covers {} of window {window}'s picture, which does not show it.",
            covered.join(" and ")
        )
    }

    /// A new picture of `window` without its controls, noting in `observed`
    /// how it differs from the last one. Empty when none could be taken.
    async fn show(
        &self,
        session: &str,
        pid: i64,
        window: i64,
        observed: &mut Observed<'_>,
    ) -> Result<Vec<Value>, HarnessError> {
        match self.window_picture(session, pid, window).await {
            Some(picture) => self.present(session, window, picture, observed).await,
            None => Ok(Vec::new()),
        }
    }

    /// Show the agent a new picture of `window`, unless it has the same one.
    async fn present(
        &self,
        session: &str,
        window: i64,
        picture: Vec<u8>,
        observed: &mut Observed<'_>,
    ) -> Result<Vec<Value>, HarnessError> {
        observed.picture = self.difference(session, window, picture.clone()).await;
        if observed.picture == Some(looks::Difference::None) {
            return Ok(Vec::new());
        }
        let reads = {
            let mut shown = self.shown.lock().unwrap();
            shown.note(session, window, &picture, &Value::Null);
            shown.draws(session, window)
        };
        let block = json!({
            "type": "image", "mimeType": "image/jpeg",
            "data": base64::engine::general_purpose::STANDARD.encode(&picture),
        });
        let (picture, _, words) = self.keep(&block, None, reads).await?;
        let last = self.shown.lock().unwrap().words(session, window, &words);
        let words = crate::text_marks::describe_new(&words, &last).map(|words| text(&words));
        Ok([picture].into_iter().chain(words).collect())
    }

    /// How a new picture of `window` differs from the last one the agent saw.
    async fn difference(&self, session: &str, window: i64, picture: Vec<u8>) -> Option<looks::Difference> {
        let before = self.shown.lock().unwrap().last(session, window)?;
        tokio::task::spawn_blocking(move || looks::difference(&before, &picture)).await.ok()?
    }

    /// A picture of one window, without reading its controls; the window's
    /// rows and tokens stay valid.
    async fn window_picture(&self, session: &str, pid: i64, window: i64) -> Option<Vec<u8>> {
        let mut read = json!({
            "session": session, "pid": pid, "window_id": window,
            "include_accessibility_tree": false,
        });
        observation::with_picture(&mut read);
        let answer = self.driver("get_window_state", &read).await.ok()?;
        picture_in(&answer)
    }

    async fn save_jpeg(&self, data: Vec<u8>) -> Result<Value, HarnessError> {
        let saved = self
            .host
            .attachments()
            .save_image(SaveImageAttachment {
                data: data.into(),
                media_type: ImageMediaType::Jpeg,
                name: None,
            })
            .await
            .map_err(|error| HarnessError::harness(error.message, error.code))?;
        Ok(json!({ "type": "image", "attachment": saved }))
    }

    async fn answer_aimed(
        &self,
        tool: &str,
        arguments: &Value,
        aims: Option<i64>,
        check: Option<&InputCheck<'_>>,
    ) -> Result<Value, HarnessError> {
        let mut request = json!({ "method": "call", "tool": tool, "arguments": arguments });
        if let Some(window) = aims {
            request["pointer"] = json!(window);
        }
        let sent = self.helper.request_checked(request, || {
            check.map_or(Ok(()), |guard| guard.validate(&self.access, Instant::now()))
        });
        if !["get_window_state", "list_windows", "list_apps"].contains(&tool) {
            interrupt::acting();
        }
        let answer = match tool {
            "get_window_state" => timing::stage(Stage::Read, sent).await,
            _ if catalog::acts(tool) => timing::stage(Stage::Action, sent).await,
            _ => sent.await,
        }?.map_err(failed)?;
        if tool == "get_window_state" {
            self.views.lock().unwrap().note(arguments, &answer);
        }
        Ok(answer)
    }

    /// Call the driver, with a failure of the tool as the error.
    async fn driver(&self, tool: &str, arguments: &Value) -> Result<Value, HarnessError> {
        self.driver_checked(tool, arguments, None).await
    }

    async fn driver_checked(
        &self, tool: &str, arguments: &Value, check: Option<&InputCheck<'_>>,
    ) -> Result<Value, HarnessError> {
        let answer = self.answer_aimed(tool, arguments, None, check).await?;
        if answer["isError"] == true {
            return Err(failed(joined(answer["content"].as_array().map_or(&[], Vec::as_slice))));
        }
        Ok(answer)
    }

    /// The content of an answer, with its pictures kept as attachments: the
    /// session log and the model request refer to them instead of holding
    /// their bytes.
    async fn content(&self, session: &str, answer: &Value) -> Result<Vec<Value>, HarnessError> {
        let blocks = answer["content"].as_array().ok_or_else(|| {
            HarnessError::harness("Cua Driver returned a result without content", INVALID_RESULT)
        })?;
        let state = &answer["structuredContent"];
        if let (Some(window), Some(width), Some(height)) = (
            state["window_id"].as_i64(),
            state["screenshot_width"].as_f64(),
            state["screenshot_height"].as_f64(),
        ) && width > 0.0
            && height > 0.0
        {
            let bounds = &state["window_bounds"];
            let side = |key: &str| bounds[key].as_f64();
            let bounds = match (side("x"), side("y"), side("width"), side("height")) {
                (Some(x), Some(y), Some(w), Some(h)) if w > 0.0 && h > 0.0 => Some([x, y, w, h]),
                _ => None,
            };
            let frame = Frame {
                picture: (width, height),
                bounds,
            };
            self.frames.lock().unwrap().insert(window, frame);
            if let Some(picture) = picture_in(answer) {
                self.shown.lock().unwrap().note(session, window, &picture, state);
            }
        }
        let rows = state["elements"].as_array().filter(|rows| !rows.is_empty());
        let marked = rows.zip(state["snapshot_id"].as_str());
        // A read of what changed lists few rows in any window. Only one that
        // shows few in full draws its own text.
        let partial = matches!(state["since_status"].as_str(), Some("diff" | "no_change"));
        let reads = !partial
            || state["window_id"].as_i64().is_none_or(|id| self.shown.lock().unwrap().draws(session, id));
        let mut content = Vec::with_capacity(blocks.len());
        for block in blocks {
            match block["type"].as_str() {
                Some("text") => content.push(json!({ "type": "text", "text": block["text"] })),
                Some("image") => {
                    let (picture, marks, words) = self
                        .keep(block, marked.map(|(rows, _)| rows.as_slice()), reads)
                        .await?;
                    content.push(picture);
                    match (state["snapshot_id"].as_str(), marks > 0) {
                        (Some(snapshot), true) => content.push(text(&format!(
                            "The numbers on this picture are the rows [N] of this read. Act on one with element_token {snapshot}:N."
                        ))),
                        // A read with its element list does not repeat the
                        // token line of a markdown-only read.
                        (Some(snapshot), false) if state["tree_format"] == "both" => content.push(
                            text(&format!("element_token for row [N] = {snapshot}:N.")),
                        ),
                        _ => {}
                    }
                    if let Some(window) = state["window_id"].as_i64() {
                        self.shown.lock().unwrap().words(session, window, &words);
                    }
                    if let Some(words) = crate::text_marks::describe(&words) {
                        content.push(text(&words));
                    }
                }
                // Other block kinds carry nothing for the model.
                _ => {}
            }
        }
        Ok(content)
    }

    /// Keep a picture as an attachment, with the numbered marks of `rows`
    /// drawn on it when there are any. Returns it, the number of marks and,
    /// with `reads`, for a picture with few marks, such as a canvas
    /// application's, the text read off it.
    async fn keep(
        &self,
        block: &Value,
        rows: Option<&[Value]>,
        reads: bool,
    ) -> Result<(Value, usize, Vec<crate::text_marks::Found>), HarnessError> {
        let invalid = || {
            HarnessError::harness("Cua Driver returned an unreadable picture", INVALID_RESULT)
        };
        let media_type = match block["mimeType"].as_str() {
            Some("image/png") => ImageMediaType::Png,
            Some("image/jpeg") => ImageMediaType::Jpeg,
            _ => return Err(invalid()),
        };
        let data = block["data"]
            .as_str()
            .and_then(|data| base64::engine::general_purpose::STANDARD.decode(data).ok())
            .ok_or_else(invalid)?;
        let annotated = match rows {
            Some(rows) => {
                let (data, rows) = (data.clone(), rows.to_vec());
                let drawn = tokio::task::spawn_blocking(move || {
                    let started = Instant::now();
                    let (canvas, marks) = crate::marks::draw(&data, &rows)?;
                    let drew = started.elapsed();
                    let picture = crate::marks::encode(&canvas)?;
                    Some((picture, marks, drew, started.elapsed() - drew))
                });
                drawn.await.ok().flatten().map(|(picture, marks, drew, encoded)| {
                    timing::add(Stage::Marks, drew);
                    timing::add(Stage::MarksEncode, encoded);
                    (picture, marks)
                })
            }
            None => None,
        };
        let marks = annotated.as_ref().map_or(0, |(_, marks)| *marks);
        let words = if reads && marks < FEW_MARKS {
            let original = data.clone();
            let reading = tokio::task::spawn_blocking(move || {
                let size = image::ImageReader::new(std::io::Cursor::new(&original))
                    .with_guessed_format()
                    .ok()
                    .and_then(|reader| reader.into_dimensions().ok());
                size.map_or_else(Vec::new, |(width, height)| {
                    crate::text_marks::find(&original, width, height)
                })
            });
            // The first recognition after login loads Vision's models, which
            // can take far longer than a read should; that picture goes
            // without its text.
            timing::stage(Stage::Text, tokio::time::timeout(TEXT_WAIT, reading))
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let (data, media_type) = match annotated {
            Some((marked, _)) => (marked, ImageMediaType::Jpeg),
            None => (data, media_type),
        };
        let saved = self
            .host
            .attachments()
            .save_image(SaveImageAttachment { data: data.into(), media_type, name: None })
            .await
            .map_err(|error| HarnessError::harness(error.message, error.code))?;
        Ok((json!({ "type": "image", "attachment": saved }), marks, words))
    }

    /// macOS permissions, in the form the permission page reads. `application`
    /// is the one the user allows in System Settings.
    ///
    /// # Errors
    /// The helper did not answer.
    pub async fn system_status(&self) -> Result<Value, String> {
        let status = self.helper.once(&["permissions"]).await?;
        let mut application = match status["application"]["path"].as_str() {
            Some(path) => json!({ "name": status["application"]["name"], "path": path }),
            None => own_bundle().map_or(Value::Null, |path| {
                let name = path.file_stem().map(|name| name.to_string_lossy().into_owned());
                json!({ "name": name, "path": path })
            }),
        };
        if let Some(path) = application["path"].as_str().map(str::to_owned) {
            let read = async || {
                self.helper.once(&["icons", &path]).await.map(|icons| icons[&path].clone())
            };
            let icon = self.icon.get_or_try_init(read).await?;
            if icon.is_string() {
                application["icon"] = icon.clone();
            }
        }
        let process = json!({ "pid": std::process::id() });
        Ok(json!({
            "platform": "darwin",
            "accessibility": status["accessibility"],
            "screenRecording": status["screenRecording"],
            "helper": process,
            "parent": process,
            "launchApplication": application,
            "engine": status["engine"],
        }))
    }

    /// Applications the user decided about.
    pub fn applications(&self) -> Value {
        let status = self.access.status();
        let grants = |grants: &[dsh_experimental_cua::units::u045b::CuaApplicationGrant]| {
            grants
                .iter()
                .map(|grant| json!({ "id": grant.id, "name": grant.name, "executablePath": grant.executable_path }))
                .collect::<Vec<_>>()
        };
        json!({
            "allowedApps": grants(&status.allowed_apps),
            "blockedApps": grants(&status.blocked_apps),
            "persistentAvailable": status.persistent_available,
        })
    }

    /// Icons of those applications, by path.
    ///
    /// # Errors
    /// The helper did not answer.
    pub async fn application_icons(&self) -> Result<Value, String> {
        let status = self.access.status();
        let mut arguments = vec!["icons"];
        arguments.extend(
            status
                .allowed_apps
                .iter()
                .chain(&status.blocked_apps)
                .filter_map(|grant| grant.executable_path.as_deref()),
        );
        if arguments.len() == 1 {
            return Ok(json!({}));
        }
        self.helper.once(&arguments).await
    }

    /// The icon of the application `id` that `session` used, as a PNG data
    /// URL.
    pub async fn session_app_icon(&self, session: &str, id: &str) -> Option<String> {
        self.icon(&apps::application(session, id)?).await
    }

    /// Show macOS's prompt for `permission` and its pane in System Settings.
    /// macOS shows the prompt only once, and the pane every time.
    ///
    /// # Errors
    /// The permission is unknown, or the helper or System Settings did not start.
    pub async fn request_permission(&self, permission: &str) -> Result<(), String> {
        let pane = pane(permission)?;
        let status = self.helper.once(&["request", permission]).await?;
        if status[permission] == true { Ok(()) } else { open(pane).await }
    }

    /// Open the pane of System Settings for `permission`.
    ///
    /// # Errors
    /// The permission is unknown, or System Settings did not start.
    pub async fn open_settings(&self, permission: &str) -> Result<(), String> {
        open(pane(permission)?).await
    }

    /// Remove the access of every chat to one application. The helper stops,
    /// so that input in progress ends and element tokens stop working.
    ///
    /// # Errors
    /// The decision could not be saved.
    pub async fn revoke(&self, id: &str) -> Result<(), String> {
        let saved = self.access.revoke(id);
        live::revoke(self, Some(id));
        apps::end(self, id);
        self.helper.stop().await;
        saved.map_err(|error| error.message)
    }

    /// Let chats that were refused ask again.
    ///
    /// # Errors
    /// The decision could not be saved.
    pub fn retry_approval(&self, id: &str) -> Result<(), String> {
        self.access.retry(id).map_err(|error| error.message)
    }

    /// Stop the helper when the plugin is switched off.
    pub async fn stop(&self) {
        live::revoke(self, None);
        apps::forget(self);
        self.helper.stop().await;
    }
}

/// Type each character as the key that types it. A canvas application such
/// as Blender reads key codes, and its fields stay empty when typed text
/// arrives as Unicode on one key.
/// Closes a gesture's input stream when the gesture ends without closing it.
struct Release<'a> {
    helper: &'a Helper,
    close: Option<Value>,
}

impl Drop for Release<'_> {
    fn drop(&mut self) {
        if let Some(mut close) = self.close.take() {
            close["close"] = json!(true);
            self.helper.send_detached(close);
        }
    }
}

/// Write numbers as text where a tool takes only text, such as the key 7.
fn with_texts(tool: &str, arguments: &mut Value) {
    let write = |value: &mut Value| {
        if value.is_number() {
            *value = json!(value.to_string());
        }
    };
    let named = match tool {
        STEPS => {
            for step in arguments["steps"].as_array_mut().into_iter().flatten() {
                let tool = step["tool"].as_str().unwrap_or_default().to_owned();
                if tool != STEPS && let Some(arguments) = step.get_mut("args") {
                    with_texts(&tool, arguments);
                }
            }
            return;
        }
        "hotkey" => {
            return arguments.get_mut("keys").and_then(Value::as_array_mut).into_iter().flatten().for_each(write);
        }
        "press_key" => "key",
        "type_text" => "text",
        "set_value" => "value",
        _ => return,
    };
    if let Some(value) = arguments.get_mut(named) {
        write(value);
    }
}

fn with_key_codes(tool: &str, arguments: &mut Value) {
    if tool == "type_text" {
        arguments["key_codes"] = json!(true);
    } else if tool == STEPS {
        for step in arguments["steps"].as_array_mut().into_iter().flatten() {
            if step["tool"] == "type_text" {
                step["args"]["key_codes"] = json!(true);
            }
        }
    }
}

/// The helper request for a system gesture, a key combination or a special
/// key, and the name the result gives it.
fn system_request(arguments: &Value) -> Result<(Value, String), String> {
    let keys: Vec<&str> = arguments["keys"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    match (arguments["gesture"].as_str(), arguments["special"].as_str()) {
        (Some(gesture), _) => Ok((
            json!({ "method": "system_gesture", "name": gesture }),
            gesture.to_owned(),
        )),
        (None, Some(special)) if keys.is_empty() => Ok((
            json!({ "method": "system_key", "name": special }),
            special.to_owned(),
        )),
        (None, None) if !keys.is_empty() && keys.len() <= 5 => Ok((
            json!({ "method": "system_key", "keys": keys }),
            keys.join("+"),
        )),
        _ => Err(
            "Give keys, a combination of 1 to 5 key names, or special, one special key; not both."
                .into(),
        ),
    }
}

/// Name the foreground operations, never the typed text or other private arguments.
fn foreground_actions(tool: &str, arguments: &Value) -> Option<String> {
    if tool == "bring_to_front" || arguments["delivery_mode"] == "foreground" {
        return Some(tool.to_owned());
    }
    if tool != STEPS {
        return None;
    }
    let actions: Vec<_> = arguments["steps"].as_array()?.iter()
        .filter(|step| step["args"]["delivery_mode"] == "foreground")
        .map(|step| step["tool"].as_str().filter(|name| STEP_TOOLS.contains(name)).unwrap_or("?"))
        .collect();
    (!actions.is_empty()).then(|| actions.join(", "))
}

/// Whether reads of `application` and the read after each action carry a
/// picture: for a canvas application, and for any application while the
/// chat has full control, where the agent works like a person looking at
/// the screen.
fn pictured(application: &Application, call: Option<&live::Call>) -> bool {
    observation::canvas_app(&application.name) || call.is_some_and(live::Call::full)
}

/// A step of a batch that acts without a picture check.
fn unlooked(step: &Value) -> bool {
    !step["tool"].is_null() && step["look"].is_null()
}

/// The steps without their `look`, and each step's look, when any step has
/// one or is a gesture, which DSH runs itself; `None` when the driver can run
/// all of them.
///
/// # Errors
/// A look that cannot be read.
fn looked(steps: &Value) -> Result<Option<(Value, Vec<Option<looks::Look>>)>, HarnessError> {
    let steps = steps.as_array().map(Vec::as_slice).unwrap_or_default();
    if steps.iter().all(|step| step["look"].is_null() && step["tool"] != GESTURE) {
        return Ok(None);
    }
    let mut violations = Vec::new();
    let mut looks = Vec::with_capacity(steps.len());
    let mut bare = Vec::with_capacity(steps.len());
    for (index, step) in steps.iter().enumerate() {
        let mut step = step.clone();
        let look = step.as_object_mut().and_then(|step| step.remove("look"));
        looks.push(match look.filter(|look| !look.is_null()) {
            Some(look) => looks::parse(&look)
                .map_err(|violation| violations.push(format!("step {}: {violation}", index + 1)))
                .ok(),
            None => None,
        });
        bare.push(step);
    }
    if violations.is_empty() {
        Ok(Some((Value::Array(bare), looks)))
    } else {
        Err(dsh_core_tools::units::u022b::tool_args_error(&violations))
    }
}

/// Where an action starts a drag with the left button in the background, in
/// pixels of the picture of the call's window.
fn drag_starts(tool: &str, arguments: &Value) -> Vec<(f64, f64)> {
    if arguments["delivery_mode"] == "foreground" {
        return Vec::new();
    }
    match tool {
        "drag" if arguments["button"].as_str().is_none_or(|button| button == "left") => {
            arguments["from_x"].as_f64().zip(arguments["from_y"].as_f64()).into_iter().collect()
        }
        GESTURE => gestures::drags_from(&arguments["events"]),
        _ => Vec::new(),
    }
}

fn failed(message: String) -> HarnessError {
    HarnessError::harness(message, DRIVER_FAILED)
}

/// The application bundle this process runs from.
fn own_bundle() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    executable
        .ancestors()
        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
        .map(Path::to_path_buf)
}

/// An agent that could click in DSH could answer its own permission questions.
fn refuse_itself(application: &Application) -> Result<(), HarnessError> {
    let process = application.pid == Some(i64::from(std::process::id()));
    let bundle = own_bundle().and_then(|path| path.canonicalize().ok());
    let same = bundle.is_some() && bundle.as_deref() == application.path.as_deref().map(Path::new);
    if process || same {
        return Err(HarnessError::harness(
            "DSH cannot be controlled with computer use.",
            "APP_ACCESS_DENIED",
        ));
    }
    Ok(())
}

/// What `launch_app` opens the allowed application by.
fn opened_by(application: &Application) -> Value {
    json!(application.path.as_ref().or(application.bundle_id.as_ref()).unwrap_or(&application.name))
}

/// Whether the model asked for a picture, or for none. The driver does not
/// know the option.
fn take_picture(arguments: &mut Value) -> Option<bool> {
    arguments.as_object_mut()?.remove("picture")?.as_bool()
}

/// The driver's reminder after several single actions in a row. Its own words
/// describe a call that DSH's `run_steps` does not take.
fn batch_hint(answer: &Value) -> Option<Value> {
    answer["structuredContent"]["hint"]
        .as_str()
        .is_some_and(|hint| hint.contains("in one run_steps call"))
        .then(|| text("Send the next actions you already know in one run_steps call."))
}

/// The picture of a driver answer.
fn picture_in(answer: &Value) -> Option<Vec<u8>> {
    let block = answer["content"].as_array()?.iter().find(|block| block["type"] == "image")?;
    base64::engine::general_purpose::STANDARD.decode(block["data"].as_str()?).ok()
}

fn text(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}

fn joined(content: &[Value]) -> String {
    content.iter().filter_map(|block| block["text"].as_str()).collect::<Vec<_>>().join("\n")
}

/// The window of the last step that found its element by name.
fn last_window(answer: &Value) -> Option<i64> {
    let steps = answer["structuredContent"]["steps"].as_array()?;
    steps.iter().rev().find_map(|step| step["target"]["window"]["window_id"].as_i64())
}

/// The call's name in the chat, with the detail that tells calls apart.
fn title(tool: &Tool, arguments: &Value) -> String {
    let list = |value: &Value, separator: &str| {
        value.as_array().map(|items| {
            items.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(separator)
        })
    };
    let detail = match tool.name {
        "launch_app" | "list_windows" => arguments["app"].as_str().map(str::to_owned),
        "type_text" => arguments["text"].as_str().map(str::to_owned),
        "set_value" if arguments["select"].is_object() => {
            arguments["value"].as_str().map(|text| format!("select {text}"))
        }
        "set_value" => arguments["value"].as_str().map(str::to_owned),
        "click" => arguments["action"].as_str().map(str::to_owned),
        "press_key" => arguments["key"].as_str().map(str::to_owned),
        "hotkey" => list(&arguments["keys"], "+"),
        "invoke_menu" => list(&arguments["path"], " > "),
        "scroll" => arguments["direction"].as_str().map(str::to_owned),
        DRAW => arguments["strokes"].as_array().map(|strokes| match strokes.len() {
            1 => "1 stroke".to_owned(),
            count => format!("{count} strokes"),
        }),
        "get_window_state" => arguments["query"].as_str().map(str::to_owned),
        MODEL_3D => arguments["title"].as_str().map(str::to_owned),
        STEPS => arguments["steps"].as_array().map(|steps| {
            let titles = steps.iter().filter_map(|step| Some(catalog::tool(step["tool"].as_str()?)?.title));
            titles.collect::<Vec<_>>().join(", ")
        }),
        _ => None,
    };
    match detail.filter(|detail| !detail.trim().is_empty()) {
        Some(detail) => format!("{}: {detail}", tool.title),
        None => tool.title.to_owned(),
    }
}

fn pane(permission: &str) -> Result<&'static str, String> {
    match permission {
        "accessibility" => Ok("Privacy_Accessibility"),
        "screenRecording" => Ok("Privacy_ScreenCapture"),
        other => Err(format!("unknown permission {other}")),
    }
}

async fn open(pane: &str) -> Result<(), String> {
    let url = format!("x-apple.systempreferences:com.apple.preference.security?{pane}");
    let status = tokio::process::Command::new("/usr/bin/open").arg(url).status().await;
    match status {
        Ok(status) if status.success() => Ok(()),
        _ => Err("System Settings did not open.".into()),
    }
}
