//! Timeline beside the conversation: the active-plan dock over the composer
//! (`conversation.input.dock`, order 20) and the Timeline sidebar tab
//! (`sidebar.right.pane.tab`).
//!
//! Oracle: `@deepseek-ai/dsh-timeline` 0.3.0-rc.4 `src/client/index.ts`,
//! `TaskDock.tsx` and `timeline.css`. The panel, task tree and requester are the
//! ones `dsh-experimental-timeline` ports; this module binds them to the open
//! Session: the `timeline` projection face, the shared view store, and the
//! Host's authenticated `/timeline` channel.

mod files;
mod transfer;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use dsh_experimental_timeline::units::u053b::policy::{DEFAULT_REPORT_CADENCE, MINUTE_MS, ReportCadence, app_language};
use dsh_experimental_timeline::units::u053b::protocol::{
    TIMELINE_CHANNEL, TIMELINE_EDIT, TIMELINE_LOCALE, UserEdit, UserEditResult,
};
use dsh_experimental_timeline::units::u053b::records::{TaskStatus, TimelineView};
use dsh_experimental_timeline::units::u053b::tasks::measure_all;
use dsh_experimental_timeline::units::u053b::{TimelineError, TimelineResult};
use dsh_experimental_timeline::units::u057b::actions::{
    PromptMode, SessionActionSnapshot, TaskRequester, TimelineActionTransport,
};
use dsh_experimental_timeline::units::u057b::panel::{PanelEvent, PanelSettings, TimelinePanelView};
use dsh_experimental_timeline::units::u057b::progress::{Fill, Moves, progress_bar};
use dsh_experimental_timeline::units::u057b::store::{TimelineTab, ViewState};
use dsh_experimental_timeline::units::u057b::task_actions::PlaybackState;
use dsh_experimental_timeline::units::u057b::task_tree::TaskTreeEvent;
use dsh_experimental_timeline::units::u057c::{copy, style};
use dsh_experimental_timeline::units::u074b::progress::format_progress;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Catalog, icon};
use gpui::{AnyElement, Context, Entity, FontWeight, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

#[cfg(test)]
mod panel_tests;

/// `timeline.css` `.timeline-dock-bar` height.
const BAR_HEIGHT: f32 = 36.0;
/// `.timeline-dock-title` `max-width: min(30%, 18ch)`; one `ch` of the 13px UI face.
const TITLE_MAX_CH: f32 = 18.0 * 7.4;
/// The oracle dock's progress precision when no settings arrived.
const DEFAULT_DECIMALS: u8 = 2;

/// The `timeline` face of `session/projections` values, when the Timeline
/// bundle registered one.
pub(super) fn read_view(values: &Value) -> Option<Rc<TimelineView>> {
    let face = values.get("timeline")?;
    match serde_json::from_value::<TimelineView>(face.clone()) {
        Ok(view) => Some(Rc::new(view)),
        Err(error) => {
            log::warn!("timeline: unreadable projection face: {error}");
            None
        }
    }
}

/// The shared Timeline view store and the panel entity of the open Session.
#[derive(Default)]
pub(super) struct TimelineUi {
    /// The oracle `createViewStore()` both the dock and the panel read.
    state: ViewState,
    removing: bool,
    /// The open import or delete dialog.
    transfer: Option<transfer::Transfer>,
    /// Session and tree whose draft removal failed.
    remove_failed: Option<(String, String)>,
    panel: Option<Entity<TimelinePanelView>>,
    /// The bar above the composer on its way to a new value.
    moves: RefCell<Moves>,
    /// Session the panel and store belong to.
    session: Option<String>,
    /// The language last sent to the Host's `locale` endpoint.
    sent_language: Option<String>,
    /// Whether the Session had a tree when first read; `None` before that read.
    had_tree: Option<bool>,
    /// The `timeline-experimental` settings namespace, once read.
    settings: TimelineSettings,
    /// Whether `settings/describe` was requested for the current Session.
    settings_requested: bool,
    /// Whether a settings read has settled; the first-tree auto-open waits for it.
    settings_loaded: bool,
    settings_generation: u64,
}

impl TimelineUi {
    /// Whether the import or delete dialog covers the window.
    pub(super) fn dialog_open(&self) -> bool {
        self.transfer.is_some()
    }

    fn refresh_from_baseline(&mut self) {
        self.had_tree = None;
        self.settings_requested = false;
        self.settings_loaded = false;
        self.settings_generation += 1;
    }

    pub(super) fn reconnected(&mut self) {
        self.refresh_from_baseline();
        self.sent_language = None;
    }

    fn accepts_settings(&self, generation: u64) -> bool {
        generation == self.settings_generation
    }
}

/// The Timeline plugin settings the client reads (oracle `Config`, `config.ts`).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TimelineSettings {
    decimals: u8,
    segmented: bool,
    auto_open: bool,
    reports_enabled: bool,
    cadence: ReportCadence,
}

impl Default for TimelineSettings {
    fn default() -> Self {
        Self {
            decimals: DEFAULT_DECIMALS,
            segmented: true,
            auto_open: true,
            reports_enabled: true,
            cadence: DEFAULT_REPORT_CADENCE,
        }
    }
}

/// Oracle `TIMELINE_CONFIG_ID`: the loader entry and its settings namespace.
const TIMELINE_CONFIG_NAMESPACE: &str = "timeline-experimental";

/// Read the Timeline namespace of a `settings/describe` answer; absent fields keep defaults.
fn read_settings(describe: &Value) -> TimelineSettings {
    let mut settings = TimelineSettings::default();
    let value = describe
        .get("namespaces")
        .and_then(Value::as_array)
        .and_then(|namespaces| {
            namespaces.iter().find(|view| view.get("ns").and_then(Value::as_str) == Some(TIMELINE_CONFIG_NAMESPACE))
        })
        .and_then(|view| view.get("value"));
    let Some(value) = value else { return settings };
    if let Some(decimals) = value.get("progressDecimals").and_then(Value::as_u64) {
        settings.decimals = decimals.min(u64::from(u8::MAX)) as u8;
    }
    if let Some(segmented) = value.get("segmentedProgress").and_then(Value::as_bool) {
        settings.segmented = segmented;
    }
    if let Some(auto_open) = value.get("autoOpenSidebar").and_then(Value::as_bool) {
        settings.auto_open = auto_open;
    }
    if let Some(enabled) = value.get("reportsEnabled").and_then(Value::as_bool) {
        settings.reports_enabled = enabled;
    }
    if let Some(interval) = value.get("intervalMs").and_then(Value::as_f64) {
        settings.cadence.interval_ms = interval;
    }
    if let Some(factors) = value.get("rollupFactors").and_then(Value::as_array)
        && let [Some(first), Some(second)] = [factors.first(), factors.get(1)].map(|f| f.and_then(Value::as_u64))
    {
        settings.cadence.rollup_factors = [first as u32, second as u32];
    }
    settings
}

/// Oracle `SIDEBAR_AUTO_OPEN_QUERY` `(width > 768px)`.
const AUTO_OPEN_MIN_WIDTH: f32 = 768.0;

/// `@deepseek-ai/dsh-timeline` client requests over the Host transport.
struct HostTimeline {
    running: bool,
}

fn host_error(error: transport::UnaryFailure) -> TimelineError {
    match error {
        transport::UnaryFailure::Transport(message) => TimelineError::new(message),
        transport::UnaryFailure::Remote(error) => TimelineError::new(
            error.get("message").and_then(Value::as_str).unwrap_or("Timeline request failed").to_owned(),
        ),
    }
}

#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
impl TimelineActionTransport for HostTimeline {
    async fn session_snapshot(&self, _session_id: &str) -> TimelineResult<SessionActionSnapshot> {
        // The panel acts only on the Session this window shows, which is open.
        Ok(SessionActionSnapshot { removed: false, open: true, running: self.running })
    }

    async fn prompt(&self, session_id: &str, text: &str, mode: PromptMode) -> TimelineResult<()> {
        let request = json!({
            "requestId": uuid::Uuid::new_v4().to_string(),
            "sessionId": session_id,
            "content": [{ "type": "text", "text": text }],
            "mode": match mode { PromptMode::Steer => "steer", PromptMode::Queue => "queue" },
        });
        transport::unary_result::<Value>("session/prompt", json!({ "request": request }))
            .await
            .map(|_| ())
            .map_err(host_error)
    }

    async fn edit(&self, value: UserEdit) -> TimelineResult<UserEditResult> {
        let payload = serde_json::to_value(&value).map_err(|error| TimelineError::new(error.to_string()))?;
        let reply = transport::channel_call(TIMELINE_CHANNEL, TIMELINE_EDIT, payload).await.map_err(host_error)?;
        serde_json::from_value(reply).map_err(|_| TimelineError::new("Invalid Timeline edit response"))
    }
}

impl Hero {
    /// The open Session carries a `timeline` face, so the bundle is on.
    pub(super) fn timeline_enabled(&self) -> bool {
        self.timeline_view().is_some()
    }

    fn timeline_view(&self) -> Option<Rc<TimelineView>> {
        self.turn.projections.borrow().timeline.clone()
    }

    fn timeline_language(cx: &gpui::App) -> String {
        cx.global::<Catalog>().locale().code().to_owned()
    }

    fn timeline_requester(&self, cx: &gpui::App) -> TaskRequester<HostTimeline> {
        TaskRequester::new(Arc::new(HostTimeline { running: self.turn.running() }), Self::timeline_language(cx))
    }

    /// Follow a projection refresh: reset the store for another Session, send
    /// the browser language once per change, and push the view to the panel.
    pub(super) fn sync_timeline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.turn.session.clone();
        if self.timeline.session != session {
            self.timeline.state = ViewState::default();
            self.timeline.removing = false;
            self.timeline.transfer = None;
            self.timeline.remove_failed = None;
            self.timeline.settings = TimelineSettings::default();
            self.timeline.refresh_from_baseline();
            // An open tab follows the window to the next Session.
            if let Some(panel) = &self.timeline.panel {
                let session = session.clone().unwrap_or_default();
                panel.update(cx, |panel, cx| panel.switch_session(session, cx));
            }
            self.timeline.session = session;
        }
        let view = self.timeline_view();
        if view.is_some() && !self.timeline.settings_requested {
            self.timeline.settings_requested = true;
            let target = self.turn.session.clone();
            let generation = self.timeline.settings_generation;
            cx.spawn_in(window, async move |hero, cx| {
                let describe = transport::unary::<Value>("settings/describe", json!({})).await;
                let _ = hero.update_in(cx, |hero, window, cx| {
                    if hero.turn.session != target || !hero.timeline.accepts_settings(generation) { return; }
                    match describe {
                        Ok(describe) => {
                            hero.timeline.settings = read_settings(&describe);
                            hero.timeline.settings_loaded = true;
                            hero.sync_timeline(window, cx);
                            cx.notify();
                        }
                        Err(error) => {
                            log::warn!("timeline: settings were not read: {error}");
                            // Oracle: without an accepted value `autoOpenSidebar === true` fails.
                            hero.timeline.settings.auto_open = false;
                            hero.timeline.settings_loaded = true;
                            hero.sync_timeline(window, cx);
                        }
                    }
                });
            })
            .detach();
        }
        // Oracle 'timeline: first task tree': the first tree of a Session that
        // had none opens the tab (`autoOpenSidebar`, on by default) on a wide window.
        // Only what the Host answered counts: a tree that came while the Session
        // was away is not its first.
        if let Some(view) = view.as_ref().filter(|_| self.turn.limits_settled()) {
            let has_tree = !view.trees.is_empty();
            match self.timeline.had_tree {
                None => self.timeline.had_tree = Some(has_tree),
                // Oracle: wait for the accepted setting before opening a panel.
                Some(false) if has_tree && self.timeline.settings_loaded => {
                    self.timeline.had_tree = Some(true);
                    if self.timeline.settings.auto_open
                        && f32::from(window.viewport_size().width) > AUTO_OPEN_MIN_WIDTH
                        && !self.timeline_tab_open()
                    {
                        self.open_timeline_tab(window, cx);
                    }
                }
                _ => {}
            }
        }
        if view.is_some() {
            // Oracle 'timeline: browser language': the Host writes reports in it.
            let language = serde_json::to_value(app_language(&Self::timeline_language(cx)))
                .ok()
                .and_then(|value| value.as_str().map(str::to_owned));
            if let Some(language) = language.filter(|language| self.timeline.sent_language.as_ref() != Some(language)) {
                self.timeline.sent_language = Some(language.clone());
                cx.spawn(async move |_, _| {
                    if let Err(error) =
                        transport::channel_call(TIMELINE_CHANNEL, TIMELINE_LOCALE, json!(language)).await
                    {
                        log::warn!("timeline: locale was not sent: {}", host_error(error));
                    }
                })
                .detach();
            }
        }
        if let Some(panel) = self.timeline.panel.clone() {
            let running = self.turn.running();
            let language = Self::timeline_language(cx);
            let settings = self.timeline.settings.clone();
            panel.update(cx, |panel, cx| {
                panel.settings = PanelSettings {
                    progress_decimals: u32::from(settings.decimals),
                    segmented_progress: settings.segmented,
                    reports_enabled: settings.reports_enabled,
                    cadence: settings.cadence,
                };
                panel.view = view.clone();
                panel.playback = PlaybackState {
                    annotations: Rc::new(view.as_ref().map(|view| view.annotations.clone()).unwrap_or_default()),
                    trees: Rc::new(view.as_ref().map(|view| view.trees.clone()).unwrap_or_default()),
                    now: crate::platform::date_now(),
                };
                panel.running = running;
                panel.language = language;
                cx.notify();
            });
        }
    }

    /// Whether the open Session is a blank draft, as `TaskDock`'s `useSession` reads it.
    fn timeline_draft(&self) -> bool {
        self.turn.has_no_turns() && !self.turn.busy() && !self.turn.running() && self.queued_rows().is_empty()
    }

    /// Oracle `TaskDock`: the active plan's title, progress and an open control.
    pub(super) fn timeline_dock(&self, width: f32, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.timeline_view()?;
        let state = self.panel_state(cx);
        let session = self.turn.session.clone()?;
        let draft = self.timeline_draft();
        let failed = self
            .timeline
            .remove_failed
            .as_ref()
            .is_some_and(|(failed, tree)| *failed == session && Some(tree) == view.active_tree_id.as_ref());
        let tree = view.trees.iter().find(|tree| Some(&tree.id) == view.active_tree_id.as_ref())?;
        let measures = measure_all(&tree.tasks, self.timeline.settings.segmented);
        let overall = measures.get(&None);
        let progress = overall.map_or(0.0, |measure| measure.progress);
        let status = overall.map_or(TaskStatus::Pending, |measure| measure.status);
        let parts = overall.and_then(|measure| measure.parts.clone());
        let showing_tree = showing(&state, &tree.id, view.active_tree_id.as_ref());
        let language = Self::timeline_language(cx);
        let theme = cx.theme();
        let p = theme.palette;
        let shadow = theme.elevation_panel(p.alias_border_l1);
        let percent = format_progress(progress, self.timeline.settings.decimals);
        let fill = Fill::new(progress, parts.as_ref());
        let mut moves = self.timeline.moves.borrow_mut();
        if moves.follow([(tree.id.clone(), fill, false)]) {
            window.request_frame_here();
        }
        let fill = moves.fill(&tree.id, fill);
        let title_max = (width * 0.3).min(TITLE_MAX_CH);
        let remove_label =
            copy::translate(&language, if failed { "draftRemoveFailed" } else { "removeDraftTree" }, &[]);
        let tree_id = tree.id.clone();
        let toggle_label = copy::translate(
            &language,
            if showing_tree && self.timeline_tab_open() { "closeTaskTree" } else { "openTaskTree" },
            &[],
        );
        let mut bar = div()
            .id("timeline-dock-bar")
            .relative()
            .flex()
            .items_center()
            .gap(px(10.0))
            .w(px(width))
            .h(px(BAR_HEIGHT))
            .py(px(4.0))
            .pl(px(12.0))
            .pr(px(5.0))
            .rounded(px(radius::MD))
            .backdrop_filter(px(40.0), 1.5)
            .bg(p.specific_menu)
            .shadow(shadow)
            .cursor_pointer()
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(p.alias_label_primary)
            .hover(|bar| bar.bg(p.alias_interactive_bg_hover))
            .active(|bar| bar.bg(p.alias_interactive_bg_active))
            .on_click(cx.listener(move |hero, _, window, cx| hero.toggle_timeline_tree(window, cx)))
            .child(
                div()
                    .flex_none()
                    .min_w_0()
                    .max_w(px(title_max))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_weight(FontWeight::MEDIUM)
                    .child(tree.title.clone()),
            )
            .child(div().flex_1().min_w(px(24.0)).child(progress_bar(
                fill,
                status,
                8.0,
                (self.turn.running() && status == TaskStatus::Active).then(|| "timeline-dock-flow".into()),
                cx,
            )))
            .child(
                style::tabular(div()).flex_none().text_color(p.alias_label_secondary).child(format!("{percent}%")),
            )
            .child(
                div()
                    .id("timeline-dock-toggle")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded_full()
                    .text_color(p.alias_label_secondary)
                    .child(icon("right-up-outline").size(16.0).rotate(if showing_tree && self.timeline_tab_open() {
                        180.0
                    } else {
                        0.0
                    }))
                    .child(div().absolute().size(px(1.0)).overflow_hidden().child(toggle_label)),
            );
        if draft {
            bar = bar.child(
                div()
                    .id("timeline-dock-remove")
                    .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 6.0)), dsh_ui_prelude::touch::slop(28.0))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded_full()
                    .text_color(p.alias_label_secondary)
                    .when(failed, |button| button.text_color(p.alias_state_error_primary))
                    .when(self.timeline.removing, |button| button.opacity(0.5))
                    .when(!self.timeline.removing, |button| {
                        button.cursor_pointer().on_click(cx.listener(move |hero, _, window, cx| {
                            cx.stop_propagation();
                            hero.remove_timeline_draft(tree_id.clone(), window, cx);
                        }))
                    })
                    .child(icon("close-outline").size(16.0))
                    .child(div().absolute().size(px(1.0)).overflow_hidden().child(remove_label)),
            );
        }
        Some(bar.into_any_element())
    }

    /// The view store, read from the panel while it lives.
    fn panel_state(&self, cx: &gpui::App) -> ViewState {
        self.timeline.panel.as_ref().map_or_else(|| self.timeline.state.clone(), |panel| panel.read(cx).state.clone())
    }

    fn timeline_tab_open(&self) -> bool {
        self.panels.timeline_active()
    }

    /// Oracle `toggle(tree)`: show the plan's task list, or collapse the
    /// sidebar when it already shows it.
    fn toggle_timeline_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.timeline_view() else { return };
        let Some(tree) = view.trees.iter().find(|tree| Some(&tree.id) == view.active_tree_id.as_ref()) else {
            return;
        };
        let mut state = self.panel_state(cx);
        let showing_tree = showing(&state, &tree.id, view.active_tree_id.as_ref());
        state.tree = Some(tree.id.clone());
        state.tab = TimelineTab::Tasks;
        state.details.tasks.clear();
        self.timeline.state = state;
        if showing_tree && self.timeline_tab_open() {
            self.toggle_right(window, cx);
        } else {
            self.open_timeline_tab(window, cx);
        }
        let next = self.timeline.state.clone();
        if let Some(panel) = &self.timeline.panel {
            panel.update(cx, |panel, cx| {
                panel.state = next;
                cx.notify();
            });
        }
        cx.notify();
    }

    fn remove_timeline_draft(&mut self, tree: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else { return };
        if self.timeline.removing || self.timeline.transfer.is_some() || !self.timeline_draft()
            || !self.timeline_view().is_some_and(|view| view.active_tree_id.as_ref() == Some(&tree))
        { return; }
        let generation = self.turn.follow_generation;
        self.timeline.removing = true;
        self.timeline.remove_failed = None;
        let requester = self.timeline_requester(cx);
        cx.spawn_in(window, async move |hero, cx| {
            let result = requester.remove_tree(&session, &tree, true).await;
            let _ = hero.update_in(cx, |hero, window, cx| {
                if hero.turn.session.as_ref() != Some(&session) { return; }
                hero.timeline.removing = false;
                if hero.turn.follow_generation != generation { return; }
                match result {
                    Ok(_) => {
                        hero.timeline.state.forget_tree(&tree);
                        hero.refresh_projections(window, cx);
                    }
                    Err(error) => {
                        log::warn!("timeline: draft removal failed: {error}");
                        hero.timeline.remove_failed = Some((session.clone(), tree.clone()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Close the Timeline's open dialog or menu. Returns whether there was one.
    pub(super) fn dismiss_timeline(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.timeline.transfer.is_some() {
            self.dismiss_timeline_transfer(window, cx);
            return true;
        }
        self.timeline.panel.clone().is_some_and(|panel| panel.update(cx, |panel, cx| panel.close_menu(cx)))
    }

    /// The panel entity of this Session, made on first open.
    pub(super) fn timeline_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TimelinePanelView> {
        if let Some(panel) = self.timeline.panel.clone() {
            return panel;
        }
        let session = self.turn.session.clone().unwrap_or_default();
        let language = Self::timeline_language(cx);
        let panel = cx.new(|cx| {
            let mut panel = TimelinePanelView::new(
                session,
                PlaybackState::default(),
                language,
                cx,
            );
            panel.sidebar_expanded_visible = true;
            panel
        });
        panel.update(cx, |panel, _| panel.state = self.timeline.state.clone());
        cx.observe_in(&panel, window, |hero, panel, window, cx| {
            let events = panel.update(cx, |panel, _| panel.take_events());
            if hero.timeline.panel.as_ref() != Some(&panel)
                || hero.turn.session.as_ref() != Some(&panel.read(cx).session_id)
            { return; }
            for event in events {
                hero.timeline_event(event, window, cx);
            }
        })
        .detach();
        self.timeline.panel = Some(panel.clone());
        // Oracle `createMinuteClock`: the panel's `now` advances on each wall-clock minute.
        cx.spawn_in(window, async move |hero, cx| {
            loop {
                let remainder = crate::platform::date_now().rem_euclid(MINUTE_MS);
                let wait = std::time::Duration::from_millis((MINUTE_MS - remainder).max(1.0) as u64);
                cx.background_executor().timer(wait).await;
                let alive = hero.update_in(cx, |hero, window, cx| {
                    hero.sync_timeline(window, cx);
                    hero.timeline.panel.is_some()
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
        self.sync_timeline(window, cx);
        panel
    }

    /// Oracle `openTask(tree, task?)` from the tool card: select the tree, or open one task's
    /// page, and show the Timeline tab.
    pub(super) fn open_timeline_task(
        &mut self,
        tree: String,
        task: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut state = self.panel_state(cx);
        state.open(&tree, task.as_ref());
        self.timeline.state = state.clone();
        if let Some(panel) = &self.timeline.panel {
            panel.update(cx, |panel, cx| {
                panel.state = state;
                cx.notify();
            });
        }
        self.open_timeline_tab(window, cx);
        cx.notify();
    }

    pub(super) fn open_timeline_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let panel = self.timeline_panel(window, cx);
        self.reveal_timeline_tab(panel, window, cx);
    }

    fn settle_timeline_control(&mut self, priority: bool, ok: bool, cx: &mut Context<Self>) {
        if let Some(panel) = self.timeline.panel.clone() {
            panel.update(cx, |panel, cx| panel.control_settled(priority, ok, cx));
        }
    }

    fn timeline_event(&mut self, event: PanelEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else { return };
        let requester = self.timeline_requester(cx);
        match event {
            PanelEvent::TaskTree(TaskTreeEvent::Request(request)) => {
                cx.spawn_in(window, async move |hero, cx| {
                    let result = requester.send(&session, request).await;
                    if let Err(error) = &result {
                        log::warn!("timeline: request failed: {error}");
                    }
                    let _ = hero.update_in(cx, |hero, window, cx| {
                        hero.settle_timeline_control(false, result.is_ok(), cx);
                        hero.refresh_projections(window, cx);
                    });
                })
                .detach();
            }
            PanelEvent::Priority(request) => {
                cx.spawn_in(window, async move |hero, cx| {
                    let result = requester.set_priority(&session, request).await;
                    if let Err(error) = &result {
                        log::warn!("timeline: priority change failed: {error}");
                    }
                    let _ = hero.update_in(cx, |hero, window, cx| {
                        hero.settle_timeline_control(true, result.is_ok(), cx);
                        hero.refresh_projections(window, cx);
                    });
                })
                .detach();
            }
            PanelEvent::Annotate(request) => {
                let id = request.id.clone();
                cx.spawn_in(window, async move |hero, cx| {
                    let result = requester.annotate(&session, request).await;
                    if let Err(error) = &result {
                        log::warn!("timeline: note failed: {error}");
                    }
                    let _ = hero.update_in(cx, |hero, window, cx| {
                        if let Some(panel) = hero.timeline.panel.clone() {
                            panel.update(cx, |panel, cx| panel.annotation_settled(&id, result.map_err(|_| ()), cx));
                        }
                        hero.refresh_projections(window, cx);
                    });
                })
                .detach();
            }
            PanelEvent::TaskTree(TaskTreeEvent::Remove(tree)) => {
                self.open_tree_transfer(Some(tree), window, cx);
            }
            PanelEvent::TaskTree(TaskTreeEvent::Import) => {
                self.open_tree_transfer(None, window, cx);
            }
            PanelEvent::TaskTree(TaskTreeEvent::Export(tree)) => {
                self.export_timeline_tree(tree, None, window, cx);
            }
            _ => {}
        }
    }
}

/// The tab chip glyph: `TimelineIcon`, the guide card's icon.
pub(super) fn tab_icon(cx: &gpui::App) -> AnyElement {
    dsh_experimental_timeline::units::u074b::timeline_icon::render_timeline_icon(16.0, cx)
}

/// The Start page card glyph, `TimelineIcon` at the guide's 26px.
pub(super) fn guide_icon(cx: &gpui::App) -> AnyElement {
    dsh_experimental_timeline::units::u074b::timeline_icon::render_timeline_icon(26.0, cx)
}

/// The Start page card description, the locale's `guide`.
pub(super) fn guide_description(cx: &gpui::App) -> gpui::SharedString {
    copy::translate(cx.global::<Catalog>().locale().code(), "guide", &[]).into()
}

/// The tab title, the locale's `title`.
pub(super) fn tab_title(cx: &gpui::App) -> gpui::SharedString {
    copy::translate(cx.global::<Catalog>().locale().code(), "title", &[]).into()
}

/// Oracle `showingTree`: the panel shows `tree`'s task list with no detail open.
fn showing(state: &ViewState, tree: &str, active: Option<&String>) -> bool {
    state.tree.as_ref().or(active).is_some_and(|shown| shown == tree)
        && state.tab == TimelineTab::Tasks
        && state.details.tasks.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_without_timeline_reads_as_absent() {
        assert!(read_view(&json!({ "todos": [] })).is_none());
    }

    #[test]
    fn an_unreadable_face_reads_as_absent() {
        assert!(read_view(&json!({ "timeline": { "trees": [], "surprise": 1 } })).is_none());
    }

    #[test]
    fn an_empty_face_reads_as_a_view() {
        let view = read_view(&json!({
            "timeline": { "trees": [], "annotations": [], "activeTreeId": null, "reports": [], "error": null }
        }))
        .expect("view");
        assert!(view.trees.is_empty());
    }

    #[test]
    fn the_active_tree_shows_until_a_detail_or_another_tab_opens() {
        let active = "tree-1".to_owned();
        let mut state = ViewState::default();
        assert!(showing(&state, "tree-1", Some(&active)));
        state.tab = TimelineTab::Timeline;
        assert!(!showing(&state, "tree-1", Some(&active)));
        state.tab = TimelineTab::Tasks;
        state.tree = Some("tree-2".into());
        assert!(!showing(&state, "tree-1", Some(&active)));
    }

    #[test]
    fn saved_settings_replace_the_defaults_and_absent_fields_keep_them() {
        let describe = json!({"namespaces": [
            {"ns": "other", "value": {"progressDecimals": 0}},
            {"ns": "timeline-experimental", "value": {
                "progressDecimals": 0, "segmentedProgress": false, "autoOpenSidebar": false,
                "intervalMs": 600000, "rollupFactors": [3, 2]
            }}
        ]});
        let settings = read_settings(&describe);
        assert_eq!(settings.decimals, 0);
        assert!(!settings.segmented && !settings.auto_open && settings.reports_enabled);
        assert_eq!(settings.cadence.interval_ms, 600000.0);
        assert_eq!(settings.cadence.rollup_factors, [3, 2]);
        assert_eq!(read_settings(&json!({"namespaces": []})), TimelineSettings::default());
    }

    #[test]
    fn timeline_reconnect_keeps_the_panel_choice_but_rechecks_the_hosts_baseline() {
        let mut timeline = TimelineUi {
            had_tree: Some(false),
            settings_requested: true,
            settings_loaded: true,
            sent_language: Some("ja".into()),
            ..Default::default()
        };
        timeline.state.tab = TimelineTab::Timeline;
        timeline.state.tree = Some("checked-plan".into());
        let old_read = timeline.settings_generation;
        timeline.reconnected();
        assert!(!timeline.accepts_settings(old_read));
        assert!(!timeline.settings_requested && !timeline.settings_loaded);
        assert_eq!(timeline.had_tree, None, "a tree in the first recovered snapshot is not new");
        assert_eq!(timeline.sent_language, None, "a restarted Host has not received the language");
        assert_eq!(timeline.state.tab, TimelineTab::Timeline);
        assert_eq!(timeline.state.tree.as_deref(), Some("checked-plan"));
    }
}
