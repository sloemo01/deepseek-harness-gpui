//! Bottom composer session-status bar: exact oracle accounting, reduction, and
//! native composition for the activity, usage, and context-occupancy readings.
//!
//! The TypeScript surface is split across `ui-chat` (`StatsPills.tsx`) and
//! `ui-conversation` (`ContextMeter.tsx`). This module is the single owning
//! facade for the combined strip in the native rewrite: it decodes only the
//! fixed-size wire projections, applies the oracle's cumulative token buckets,
//! keeps the three click-open surfaces mutually exclusive, and delegates the
//! already ported glyph/panel geometry to the canonical native renderers.

use std::collections::BTreeMap;
use std::rc::Rc;

use dsh_client_ui_chat::units::u115a::settings::PerformanceUsageMode;
use dsh_client_ui_chat::units::u115a::stats_pills::{
    self, ComposerStatsOpen, SESSION_STATS_KEY, SessionStatsWireProjection, StatId, StatPillModel,
    StatsPillDispatch, StatsPillGesture, TOKEN_USAGE_KEY, TokenUsageWireProjection, WindowStats,
    activity_pill_model, apply_stats_pill_gesture, decode_session_stats, decode_token_usage,
    render_stats_pills,
};
use dsh_client_ui_conversation::units::u117c::{
    ContextBreakdown, ContextMeterDispatch, ContextMeterGesture, ContextMeterState,
    ContextPressureProjection, PopoverViewport, render_context_meter,
};
use dsh_client_ui_conversation::units::u119c::{InputBarSlot, InputBarSlotRenderer};
use dsh_llm_token_meter::units::u090b::{
    ContextBreakdownProjectionDefinition, ContextBreakdownState,
    ContextPressureProjectionDefinition, ContextPressureState, TokenMeterEvent,
};
use dsh_prelude::serde::{Deserialize, Serialize};
use dsh_prelude::serde_json::Value;
use dsh_session_session_stats::units::u028c::{
    SessionStatsProjectionDefinition, SessionStatsState,
};
use dsh_ui_prelude::gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, px};
use dsh_ui_prelude::{FluentBuilder, Locale};

/// Canonical `contextPressure` projection key.
pub const CONTEXT_PRESSURE_KEY: &str = ContextPressureProjectionDefinition::KEY;
/// Canonical `contextBreakdown` projection key.
pub const CONTEXT_BREAKDOWN_KEY: &str = ContextBreakdownProjectionDefinition::KEY;

/// Decode canonical `contextPressure` wire JSON.
pub fn decode_context_pressure(value: &Value) -> Option<ContextPressureProjection> {
    dsh_prelude::serde_json::from_value(value.clone()).ok()
}

/// Decode canonical `contextBreakdown` wire JSON.
pub fn decode_context_breakdown(value: &Value) -> Option<ContextBreakdown> {
    dsh_prelude::serde_json::from_value(value.clone()).ok()
}

/// The four disjoint provider-usage buckets accumulated by the oracle's
/// `tokenUsage` projection. Reasoning tokens are already inside output.
pub type TokenUsageBuckets = TokenUsageWireProjection;

/// Read the usage sample of one durable assistant settlement through the
/// canonical token-meter fold owner: `assistant/message.data.usage` wins;
/// otherwise the final raw `usage` chunk of an `assistant/message` or
/// `assistant/attempt` compact stream is used.
pub fn usage_of_session_event(kind: &str, data: &Value) -> Option<TokenUsageBuckets> {
    dsh_llm_token_meter::usage_projection::usage_of(&TokenMeterEvent::new(kind, 0, data.clone()))
}

/// Fixed-memory incremental owner of the oracle `tokenUsage` fold. It adapts
/// the canonical token-meter state transition so shell catch-up can consume
/// ordered committed events without retaining them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenUsageAccumulator {
    pub totals: TokenUsageBuckets,
    pub last: Option<TokenUsageReplacementSlot>,
}

/// Replacement identity and contribution of the newest sampled attempt.
pub type TokenUsageReplacementSlot = dsh_llm_token_meter::usage_projection::TokenUsageLast;

impl TokenUsageAccumulator {
    /// Fold one committed session event. Events without a usage sample leave
    /// the accumulator bit-for-bit unchanged.
    pub fn apply_event(&mut self, kind: &str, data: &Value) {
        self.apply_meter_event(&TokenMeterEvent::new(kind, 0, data.clone()));
    }

    /// Fold one lossless committed envelope. Token usage reads only kind and
    /// data, but accepting the complete envelope keeps this owner aligned with
    /// the pressure and breakdown folds at shared catch-up call sites.
    pub fn apply_meter_event(&mut self, event: &TokenMeterEvent) {
        let state = dsh_llm_token_meter::units::u090b::TokenUsageState {
            totals: self.totals,
            last: self.last,
        };
        let next =
            dsh_llm_token_meter::units::u090b::TokenUsageProjectionDefinition::apply(&state, event);
        self.totals = next.totals;
        self.last = next.last;
    }

    /// Fold an ordered committed event tail. This is a convenience for shell
    /// catch-up; long-running owners should call [`Self::apply_event`] as each
    /// event commits so memory never scales with transcript length.
    pub fn apply_events<'a>(&mut self, events: impl IntoIterator<Item = (&'a str, &'a Value)>) {
        for (kind, data) in events {
            self.apply_event(kind, data);
        }
    }

    /// Public wire view (`tokenUsage`) of the accumulated totals.
    pub fn wire_view(&self) -> TokenUsageBuckets {
        self.totals
    }
}

/// Fixed-memory incremental owner of the oracle `sessionStats` fold. This is
/// the whole-log source of the activity pill's turn/step counts and decode
/// throughput (`decodeTokens / decodeMs`), independent of transcript paging.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionStatsAccumulator {
    state: SessionStatsState,
}

impl SessionStatsAccumulator {
    /// Fold one committed event using its committed wall-clock timestamp.
    /// Passing sequence-as-time here corrupts LLM, TTFT, decode, and tool
    /// durations; shell catch-up must preserve `time`.
    pub fn apply_event(&mut self, kind: &str, time: i64, data: &Value) {
        self.state = SessionStatsProjectionDefinition::apply(&self.state, kind, time, data);
    }

    /// Fold one lossless committed envelope.
    pub fn apply_meter_event(&mut self, event: &TokenMeterEvent) {
        self.apply_event(&event.kind, event.time, &event.data);
    }

    /// Public wire view (`sessionStats`) of the accumulated totals.
    pub fn wire_view(&self) -> SessionStatsWireProjection {
        SessionStatsProjectionDefinition::view(&self.state)
    }
}

/// Complete fixed-memory accounting owner for the bottom strip. It folds the
/// same committed stream through the four oracle projections whose wire views
/// the strip reads:
///
/// - `sessionStats`: step boundaries, first-token timestamps, output-token
///   decode throughput, and matched tool wall time;
/// - `tokenUsage`: provider-reported uncached input, cache read/write, and
///   output. The provider input bucket is the full request input, so system
///   prompts, tool schemas the provider bills as input, injected context, and
///   conversation history are included exactly once in the oracle's disjoint
///   buckets — never re-estimated or dropped because they are absent from the
///   visible user prompt;
/// - `contextPressure`: the latest prompt-side provider sample plus the
///   signed surface movement that produces `projectedTokens`, paired with the
///   latest route `contextWindow`;
/// - `contextBreakdown`: the heuristic system/tools/message rows shown by the
///   occupancy popup.
///
/// The owner stores only projection states. Applying one event is atomic for
/// the composite: a surface shadow-price contract error leaves every member
/// unchanged, matching the oracle's fail-loud producer-violation behavior
/// rather than publishing a half-advanced frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionStatusAccounting {
    token_usage: TokenUsageAccumulator,
    session_stats: SessionStatsState,
    context_pressure: ContextPressureState,
    context_breakdown: ContextBreakdownState,
}

impl SessionStatusAccounting {
    pub fn new() -> Self {
        Self::default()
    }

    /// Fold one lossless committed event envelope. `surfaceOp` must survive
    /// for user/system/developer/assistant/tool surface events: without it
    /// the oracle pressure and breakdown folds correctly treat the event as
    /// non-surface, and the context gauge loses exactly the system-prompt and
    /// context-injection tokens this owner exists to preserve.
    pub fn apply_meter_event(&mut self, event: &TokenMeterEvent) -> Result<(), String> {
        let next_pressure =
            ContextPressureProjectionDefinition::apply(&self.context_pressure, event)?;
        let next_breakdown =
            ContextBreakdownProjectionDefinition::apply(&self.context_breakdown, event)?;
        let next_stats = SessionStatsProjectionDefinition::apply(
            &self.session_stats,
            &event.kind,
            event.time,
            &event.data,
        );
        let mut next_usage = self.token_usage;
        next_usage.apply_meter_event(event);

        self.context_pressure = next_pressure;
        self.context_breakdown = next_breakdown;
        self.session_stats = next_stats;
        self.token_usage = next_usage;
        Ok(())
    }

    /// Fold one committed event from wire-shaped parts. Values not carried by
    /// a transport generation may be `None`; surface events must still carry
    /// their `surfaceOp` marker whenever the source log has one.
    pub fn apply_committed_event(
        &mut self,
        kind: &str,
        seq: u64,
        time: i64,
        data: &Value,
        surface_op: Option<Value>,
        source_event_seqs: Option<Value>,
        ignorable: Option<bool>,
    ) -> Result<(), String> {
        let mut event = TokenMeterEvent::new(kind, seq, data.clone());
        event.time = time;
        event.surface_op = surface_op;
        event.source_event_seqs = source_event_seqs;
        event.ignorable = ignorable;
        self.apply_meter_event(&event)
    }

    /// Fold an ordered committed tail, stopping at the first loud token-meter
    /// contract failure. Long-running shells should instead call
    /// [`Self::apply_meter_event`] as each event commits so memory remains O(1)
    /// in transcript length.
    pub fn apply_meter_events<'a>(
        &mut self,
        events: impl IntoIterator<Item = &'a TokenMeterEvent>,
    ) -> Result<(), String> {
        for event in events {
            self.apply_meter_event(event)?;
        }
        Ok(())
    }

    /// Public typed wire views in the exact shape consumed by this facade.
    pub fn wire_views(&self) -> SessionStatusBarProjections {
        SessionStatusBarProjections {
            session_stats: Some(SessionStatsProjectionDefinition::view(&self.session_stats)),
            token_usage: Some(self.token_usage.wire_view()),
            context_pressure: Some(ContextPressureProjectionDefinition::view(
                &self.context_pressure,
            )),
            context_breakdown: Some(ContextBreakdownProjectionDefinition::view(
                &self.context_breakdown,
            )),
        }
    }

    /// Public projection-frame form of [`Self::wire_views`], using the
    /// canonical oracle keys. This is suitable for shells that catch up from
    /// committed events when the central projection service has no native
    /// frame for the session yet.
    pub fn wire_frame(&self) -> BTreeMap<String, Value> {
        let views = self.wire_views();
        let mut frame = BTreeMap::new();
        if let Some(stats) = views.session_stats {
            frame.insert(
                SESSION_STATS_KEY.to_owned(),
                dsh_prelude::serde_json::to_value(stats).unwrap_or(Value::Null),
            );
        }
        if let Some(usage) = views.token_usage {
            frame.insert(
                TOKEN_USAGE_KEY.to_owned(),
                dsh_prelude::serde_json::to_value(usage).unwrap_or(Value::Null),
            );
        }
        if let Some(pressure) = views.context_pressure {
            frame.insert(
                CONTEXT_PRESSURE_KEY.to_owned(),
                dsh_prelude::serde_json::to_value(pressure).unwrap_or(Value::Null),
            );
        }
        if let Some(breakdown) = views.context_breakdown {
            frame.insert(
                CONTEXT_BREAKDOWN_KEY.to_owned(),
                dsh_prelude::serde_json::to_value(breakdown).unwrap_or(Value::Null),
            );
        }
        frame
    }
}

/// Fixed-size projection inputs needed by the complete bottom strip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionStatusBarProjections {
    pub session_stats: Option<SessionStatsWireProjection>,
    pub token_usage: Option<TokenUsageWireProjection>,
    pub context_pressure: Option<ContextPressureProjection>,
    pub context_breakdown: Option<ContextBreakdown>,
}

impl SessionStatusBarProjections {
    /// Decode only the four canonical keys out of a projection frame. Unknown
    /// and variable-size projection values are discarded immediately.
    pub fn from_frame(values: &BTreeMap<String, Value>) -> Self {
        Self {
            session_stats: values.get(SESSION_STATS_KEY).and_then(decode_session_stats),
            token_usage: values.get(TOKEN_USAGE_KEY).and_then(decode_token_usage),
            context_pressure: values
                .get(CONTEXT_PRESSURE_KEY)
                .and_then(decode_context_pressure),
            context_breakdown: values
                .get(CONTEXT_BREAKDOWN_KEY)
                .and_then(decode_context_breakdown),
        }
    }
}

/// Which control currently owns the strip's single open popup seat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StatusBarOpen {
    #[default]
    None,
    Activity,
    Usage,
    Context,
}

/// Unified user gestures routed by native click, outside-pointer, Escape, and
/// performance-mode transitions.
#[derive(Clone, Debug, PartialEq)]
pub enum SessionStatusBarGesture {
    Stats(StatsPillGesture),
    Context(ContextMeterGesture),
    CloseAll,
    PerformanceUsageChanged(PerformanceUsageMode),
}

/// Complete controller for the combined bottom strip. The controller stores
/// only scalar projection structs and open-seat state; every replacement
/// discards the preceding wire value rather than appending history.
#[derive(Clone, Debug)]
pub struct SessionStatusBar {
    projections: SessionStatusBarProjections,
    fallback_stats: WindowStats,
    mode: PerformanceUsageMode,
    stats_open: ComposerStatsOpen,
    activity_expanded: bool,
    activity_popup_was_dialog: bool,
    usage_popup_was_dialog: bool,
    context: ContextMeterState,
}

impl Default for SessionStatusBar {
    fn default() -> Self {
        Self {
            projections: SessionStatusBarProjections::default(),
            fallback_stats: WindowStats::default(),
            mode: PerformanceUsageMode::default(),
            stats_open: ComposerStatsOpen::default(),
            activity_expanded: false,
            activity_popup_was_dialog: false,
            usage_popup_was_dialog: false,
            context: ContextMeterState::default(),
        }
    }
}

impl SessionStatusBar {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn projections(&self) -> SessionStatusBarProjections {
        self.projections
    }

    pub fn mode(&self) -> PerformanceUsageMode {
        self.mode
    }

    pub fn open(&self) -> StatusBarOpen {
        if self.stats_open.activity {
            StatusBarOpen::Activity
        } else if self.stats_open.usage {
            StatusBarOpen::Usage
        } else if self.context.open {
            StatusBarOpen::Context
        } else {
            StatusBarOpen::None
        }
    }

    /// Replace the complete projection set and windowed fallback. Losing a
    /// visible control closes its popup: in the oracle the component unmounts,
    /// taking its local open state with it.
    pub fn update(
        &mut self,
        projections: SessionStatusBarProjections,
        fallback_stats: WindowStats,
        locale: Locale,
    ) {
        self.projections = projections;
        self.fallback_stats = fallback_stats;
        self.context
            .update(projections.context_pressure, projections.context_breakdown);
        self.reconcile_availability(locale);
    }

    /// Match the composer activity control's expanded state. The oracle
    /// unmounts `ContextMeter` while that control is expanded, so expansion
    /// closes the meter popup instead of hiding it visually.
    pub fn set_activity_expanded(&mut self, expanded: bool) {
        self.activity_expanded = expanded;
        if expanded {
            self.context.close();
        }
    }

    /// Apply the real `performanceUsage` setting. Compact and Detailed use
    /// different component identities in the oracle, so every popup is a fresh
    /// gesture after a mode transition.
    pub fn set_performance_usage(&mut self, mode: PerformanceUsageMode, locale: Locale) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.close_all();
        self.reconcile_availability(locale);
    }

    /// Reduce one user gesture. Opening any control closes the other two,
    /// matching the oracle's capture-phase outside-click dismissal before a
    /// sibling trigger activates.
    pub fn apply(&mut self, gesture: SessionStatusBarGesture, locale: Locale) {
        match gesture {
            SessionStatusBarGesture::Stats(StatsPillGesture::Toggle(stat)) => {
                let model = self.stat_model(stat, locale);
                self.context.close();
                apply_stats_pill_gesture(&mut self.stats_open, StatsPillGesture::Toggle(stat));
                let open = match stat {
                    StatId::Activity => self.stats_open.activity,
                    StatId::Usage => self.stats_open.usage,
                };
                let interactive = model.is_some_and(|model| model.interactive);
                match stat {
                    StatId::Activity => self.activity_popup_was_dialog = open && interactive,
                    StatId::Usage => self.usage_popup_was_dialog = open && interactive,
                }
            }
            SessionStatusBarGesture::Stats(gesture) => {
                apply_stats_pill_gesture(&mut self.stats_open, gesture);
            }
            SessionStatusBarGesture::Context(ContextMeterGesture::Toggle) => {
                apply_stats_pill_gesture(&mut self.stats_open, StatsPillGesture::CloseAll);
                self.context.toggle();
            }
            SessionStatusBarGesture::Context(ContextMeterGesture::Close) => self.context.close(),
            SessionStatusBarGesture::CloseAll => self.close_all(),
            SessionStatusBarGesture::PerformanceUsageChanged(mode) => {
                self.set_performance_usage(mode, locale);
            }
        }
    }

    pub fn close_all(&mut self) {
        self.stats_open = ComposerStatsOpen::default();
        self.activity_popup_was_dialog = false;
        self.usage_popup_was_dialog = false;
        self.context.close();
    }

    fn stats(&self) -> WindowStats {
        self.projections
            .session_stats
            .map(WindowStats::from)
            .unwrap_or(self.fallback_stats)
    }

    /// Derive the activity pill exactly as the oracle does for the current
    /// performance mode.
    pub fn activity_model(&self, locale: Locale) -> Option<StatPillModel> {
        activity_pill_model(self.stats(), self.mode, locale)
    }

    /// Derive the whole-log usage pill. Its total is the oracle's disjoint sum:
    /// uncached input + cache-read input + cache-write input + output.
    pub fn usage_model(&self, locale: Locale) -> Option<StatPillModel> {
        stats_pills::usage_pill_model(self.projections.token_usage.as_ref(), self.mode, locale)
    }

    fn stat_model(&self, stat: StatId, locale: Locale) -> Option<StatPillModel> {
        match stat {
            StatId::Activity => self.activity_model(locale),
            StatId::Usage => self.usage_model(locale),
        }
    }

    fn reconcile_availability(&mut self, locale: Locale) {
        for stat in [StatId::Activity, StatId::Usage] {
            let open = match stat {
                StatId::Activity => self.stats_open.activity,
                StatId::Usage => self.stats_open.usage,
            };
            if !open {
                continue;
            }
            let model = self.stat_model(stat, locale);
            let was_dialog = match stat {
                StatId::Activity => self.activity_popup_was_dialog,
                StatId::Usage => self.usage_popup_was_dialog,
            };
            let identity_matches = model
                .as_ref()
                .is_some_and(|model| model.interactive == was_dialog);
            if model.is_none() || !identity_matches {
                apply_stats_pill_gesture(&mut self.stats_open, StatsPillGesture::Close(stat));
                match stat {
                    StatId::Activity => self.activity_popup_was_dialog = false,
                    StatId::Usage => self.usage_popup_was_dialog = false,
                }
            }
        }
    }

    /// Immutable render model in exact dock order: activity, usage, context.
    pub fn view(&self, locale: Locale) -> SessionStatusBarView {
        SessionStatusBarView {
            activity: self.activity_model(locale),
            usage: self.usage_model(locale),
            stats_open: self.stats_open,
            context: self.context.clone(),
            context_visible: !self.activity_expanded,
        }
    }
}

/// Render snapshot for one frame. Cloning the fixed-size models is deliberate:
/// the shell never retains a growing event or projection collection here.
#[derive(Clone, Debug)]
pub struct SessionStatusBarView {
    pub activity: Option<StatPillModel>,
    pub usage: Option<StatPillModel>,
    pub stats_open: ComposerStatsOpen,
    pub context: ContextMeterState,
    pub context_visible: bool,
}

impl SessionStatusBarView {
    /// Ordered accessible readings as they appear visually, joining pill
    /// segments with the oracle's spaced middle dot.
    pub fn readings(&self) -> Vec<String> {
        let mut readings = Vec::new();
        if let Some(activity) = &self.activity {
            readings.push(activity.text.clone());
        }
        if let Some(usage) = &self.usage {
            readings.push(usage.text.clone());
        }
        if self.context_visible
            && let Some(occupancy) = self.context.occupancy()
        {
            readings.push(format!("{}%", occupancy.percent));
        }
        readings
    }
}

pub type SessionStatusBarDispatch = Rc<dyn Fn(SessionStatusBarGesture, &mut Window, &mut App)>;

fn stats_dispatch(dispatch: &SessionStatusBarDispatch) -> StatsPillDispatch {
    let dispatch = dispatch.clone();
    Rc::new(move |gesture, window, cx| {
        dispatch(SessionStatusBarGesture::Stats(gesture), window, cx);
    })
}

fn context_dispatch(dispatch: &SessionStatusBarDispatch) -> ContextMeterDispatch {
    let dispatch = dispatch.clone();
    Rc::new(move |gesture, window, cx| {
        dispatch(SessionStatusBarGesture::Context(gesture), window, cx);
    })
}

/// Render the strip's three sibling controls in exact dock order. The owner
/// layout supplies the `conversation.composer.dock` row shell; this function
/// deliberately returns siblings rather than adding a second nested dock row.
pub fn render_session_status_bar(
    view: &SessionStatusBarView,
    language: &str,
    dispatch: &SessionStatusBarDispatch,
    viewport: PopoverViewport,
    cx: &App,
) -> Vec<AnyElement> {
    let stats_dispatch = stats_dispatch(dispatch);
    let mut entries = render_stats_pills(
        view.activity.as_ref(),
        view.usage.as_ref(),
        view.stats_open,
        &stats_dispatch,
        viewport,
        cx,
    );
    let context_dispatch = context_dispatch(dispatch);
    if view.context_visible
        && let Some(meter) =
            render_context_meter(&view.context, language, &context_dispatch, viewport, cx)
    {
        entries.push(meter);
    }
    entries
}

/// Render the complete dock row shell (`InputBar.module.css .dock`): centered,
/// 12px gaps, 4px top padding, and the reserved 22px reading height. Hero
/// owners omit the reserved height by not calling this wrapper when empty.
pub fn render_session_status_bar_dock(
    view: &SessionStatusBarView,
    language: &str,
    dispatch: &SessionStatusBarDispatch,
    viewport: PopoverViewport,
    reserve_height: bool,
    cx: &App,
) -> Option<AnyElement> {
    let entries = render_session_status_bar(view, language, dispatch, viewport, cx);
    if entries.is_empty() && !reserve_height {
        return None;
    }
    Some(
        div()
            .w_full()
            .pt(px(4.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(12.0))
            .when(reserve_height, |style| style.min_h(px(22.0)))
            .children(entries)
            .into_any_element(),
    )
}

/// InputBar slot adapter for integration. The host must either leave
/// `InputBarFacts::context_pressure` unset or move context rendering to this
/// facade; otherwise the legacy InputBar-internal meter and this unified strip
/// would duplicate the third reading.
pub fn session_status_bar_dock_slot_renderer(
    view: SessionStatusBarView,
    language: String,
    dispatch: SessionStatusBarDispatch,
) -> InputBarSlotRenderer {
    Box::new(move |slot, _locked, viewport, cx| {
        if slot != InputBarSlot::Dock {
            return None;
        }
        let entries = render_session_status_bar(&view, &language, &dispatch, viewport, cx);
        (!entries.is_empty()).then(|| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .children(entries)
                .into_any_element()
        })
    })
}

#[cfg(test)]
mod tests {
    use dsh_client_ui_chat::units::u115a::format::format_tokens;
    use dsh_prelude::serde_json::json;

    use super::*;

    fn sample_stats() -> SessionStatsWireProjection {
        SessionStatsWireProjection {
            turns: 1,
            steps: 138,
            llm_ms: 1_000,
            tool_ms: 0,
            ttft_ms: 0,
            ttft_steps: 0,
            decode_ms: 1_000,
            decode_tokens: 269,
        }
    }

    fn sample_usage() -> TokenUsageWireProjection {
        TokenUsageWireProjection {
            uncached_input_tokens: 286_000,
            output_tokens: 0,
            cache_read_tokens: 28_314_000,
            cache_write_tokens: 0,
        }
    }

    fn committed(
        kind: &str,
        seq: u64,
        time: i64,
        data: Value,
        surface_op: Option<Value>,
    ) -> TokenMeterEvent {
        let mut event = TokenMeterEvent::new(kind, seq, data);
        event.time = time;
        event.surface_op = surface_op;
        event
    }

    fn append(kind: &str, seq: u64, time: i64, data: Value) -> TokenMeterEvent {
        committed(kind, seq, time, data, Some(json!("append")))
    }

    fn text_message(role: &str, text: &str) -> Value {
        json!({
            "role": role,
            "content": [{ "type": "text", "text": text }],
            "source": { "kind": role, "provider": "mock", "model": "mock" },
        })
    }

    fn sample_bar() -> SessionStatusBar {
        let mut bar = SessionStatusBar::new();
        bar.update(
            SessionStatusBarProjections {
                session_stats: Some(sample_stats()),
                token_usage: Some(sample_usage()),
                context_pressure: Some(ContextPressureProjection {
                    pressure_tokens: Some(35_840),
                    projected_tokens: None,
                    context_window: Some(128_000),
                }),
                context_breakdown: None,
            },
            WindowStats::default(),
            Locale::En,
        );
        bar
    }

    #[test]
    fn oracle_reference_readings_are_exact() {
        let bar = sample_bar();
        let view = bar.view(Locale::En);
        assert_eq!(
            view.readings(),
            [
                "1 turns 138 steps · 269 tok/s",
                "28.6M tok · Cache hit 99%",
                "28%",
            ]
        );
        assert_eq!(format_tokens(28_600_000, Locale::En), "28.6M");
    }

    #[test]
    fn usage_total_includes_every_disjoint_prompt_and_output_bucket() {
        let usage = TokenUsageWireProjection {
            uncached_input_tokens: 100,
            output_tokens: 7,
            cache_read_tokens: 900,
            cache_write_tokens: 50,
        };
        let mut bar = SessionStatusBar::new();
        bar.update(
            SessionStatusBarProjections {
                token_usage: Some(usage),
                ..SessionStatusBarProjections::default()
            },
            WindowStats::default(),
            Locale::En,
        );
        let model = bar.usage_model(Locale::En).expect("usage pill");
        assert_eq!(model.segments[0], "1.1K tok");
        assert_eq!(model.text, "1.1K tok · Cache hit 86%");
    }

    #[test]
    fn provider_input_covering_system_and_context_is_visible_in_total() {
        let mut accumulator = TokenUsageAccumulator::default();
        accumulator.apply_event(
            "assistant/message",
            &json!({
                "turn": 1,
                "step": 0,
                "usage": {
                    "inputTokens": 10_000,
                    "outputTokens": 300,
                    "cacheReadTokens": 0,
                    "cacheWriteTokens": 0,
                }
            }),
        );
        let mut bar = SessionStatusBar::new();
        bar.update(
            SessionStatusBarProjections {
                token_usage: Some(accumulator.wire_view()),
                ..SessionStatusBarProjections::default()
            },
            WindowStats::default(),
            Locale::En,
        );
        assert_eq!(
            bar.usage_model(Locale::En).expect("usage pill").segments[0],
            "10.3K tok"
        );
    }

    #[test]
    fn composite_accounting_counts_hidden_request_input_and_projects_every_strip_reading() {
        let events = vec![
            append(
                "system/message",
                0,
                1_000,
                json!({ "message": text_message("system", "system prompt") }),
            ),
            append(
                "user/message",
                1,
                1_100,
                text_message("user", "visible prompt plus injected workspace context"),
            ),
            committed(
                "request/header",
                2,
                1_150,
                json!({
                    "header": {
                        "tools": [{ "name": "bash", "description": "run a command" }],
                    }
                }),
                None,
            ),
            committed(
                "request/context",
                3,
                1_160,
                json!({ "contextWindow": 128_000 }),
                None,
            ),
            committed(
                "step/start",
                4,
                1_200,
                json!({ "turn": 1, "step": 1 }),
                None,
            ),
            append(
                "assistant/message",
                5,
                2_200,
                json!({
                    "turn": 1,
                    "step": 1,
                    "message": text_message("assistant", "answer"),
                    "usage": {
                        "inputTokens": 10_000,
                        "outputTokens": 300,
                        "cacheReadTokens": 0,
                        "cacheWriteTokens": 0,
                    },
                    "stream": [
                        { "type": "chunk", "time": 1_400, "chunk": { "type": "text-delta", "index": 0, "text": "answer" } },
                        { "type": "chunk", "time": 2_190, "chunk": { "type": "usage", "usage": {
                            "inputTokens": 10_000,
                            "outputTokens": 300,
                            "cacheReadTokens": 0,
                            "cacheWriteTokens": 0,
                        } } },
                    ],
                }),
            ),
            committed("step/end", 6, 2_250, json!({ "turn": 1, "step": 1 }), None),
        ];
        let mut accounting = SessionStatusAccounting::new();
        accounting
            .apply_meter_events(&events)
            .expect("valid events");

        let views = accounting.wire_views();
        let usage = views.token_usage.expect("tokenUsage");
        assert_eq!(usage.uncached_input_tokens, 10_000);
        assert_eq!(usage.output_tokens, 300);
        assert_eq!(usage.total_tokens(), 10_300);

        let pressure = views.context_pressure.expect("contextPressure");
        assert_eq!(pressure.pressure_tokens, Some(10_000));
        assert_eq!(pressure.context_window, Some(128_000));
        assert!(
            pressure.projected_tokens.expect("projected surface") >= 10_000,
            "the assistant answer joins the surface after the provider sample"
        );
        let breakdown = views.context_breakdown.expect("contextBreakdown");
        assert!(breakdown.system_tokens > 0, "system prompt row is priced");
        assert!(breakdown.tools_tokens > 0, "tool schema row is priced");
        assert!(
            breakdown.message_tokens > 0,
            "visible and injected conversation context is priced"
        );

        let mut bar = SessionStatusBar::new();
        bar.update(views, WindowStats::default(), Locale::En);
        let readings = bar.view(Locale::En).readings();
        assert_eq!(readings[0], "1 turns 1 steps · 375 tok/s");
        assert_eq!(readings[1], "10.3K tok · Cache hit 0%");
        assert_eq!(readings[2], "8%");

        assert_eq!(
            SessionStatusBarProjections::from_frame(&accounting.wire_frame()),
            views,
            "wire-frame serialization must round-trip every scalar projection"
        );
    }

    #[test]
    fn composite_accounting_shadow_price_error_is_loud_and_atomic() {
        let mut accounting = SessionStatusAccounting::new();
        accounting
            .apply_committed_event(
                "compaction/summary",
                0,
                1_000,
                &json!({
                    "shadowedRange": { "start": 10, "end": 11 },
                    "shadowedTokenCount": 1,
                    "shadowedSeqs": [],
                }),
                None,
                None,
                None,
            )
            .expect("metering event arms a claim");
        let before = accounting.clone();
        let error = accounting
            .apply_committed_event(
                "user/message",
                1,
                1_100,
                &text_message("user", "replacement"),
                Some(json!({ "op": "replace", "startSeq": 12, "endSeq": 13 })),
                None,
                None,
            )
            .expect_err("mismatched shadow-price range must fail loud");
        assert!(error.contains("armed claim covers 10-11"));
        assert_eq!(
            accounting, before,
            "one bad surface event must not half-advance the composite"
        );
    }

    #[test]
    fn oracle_cache_hit_precision_table_is_exact() {
        for (cache_read, uncached, expected) in [
            (986, 14, "Cache hit 99%"),
            (991, 9, "Cache hit 99%"),
            (9_949, 51, "Cache hit 99%"),
            (995, 5, "Cache hit 99.5%"),
            (9_994, 6, "Cache hit 99.9%"),
            (9_995, 5, "Cache hit 99.95%"),
            (19_991, 9, "Cache hit 99.96%"),
            (19_997, 3, "Cache hit 99.99%"),
            (19_999, 1, "Cache hit 99.995%"),
            (39_999, 1, "Cache hit 99.998%"),
            (10_000, 0, "Cache hit 100%"),
        ] {
            let usage = TokenUsageWireProjection {
                uncached_input_tokens: uncached,
                output_tokens: 0,
                cache_read_tokens: cache_read,
                cache_write_tokens: 0,
            };
            let model = usage_pill_model_for_test(&usage);
            assert_eq!(model.segments[1], expected, "{cache_read}/{uncached}");
        }
    }

    fn usage_pill_model_for_test(usage: &TokenUsageWireProjection) -> StatPillModel {
        let mut bar = SessionStatusBar::new();
        bar.update(
            SessionStatusBarProjections {
                token_usage: Some(*usage),
                ..SessionStatusBarProjections::default()
            },
            WindowStats::default(),
            Locale::En,
        );
        bar.usage_model(Locale::En).expect("usage pill")
    }

    #[test]
    fn context_gauge_prefers_projected_tokens_rounds_like_js_and_clamps() {
        let mut bar = SessionStatusBar::new();
        bar.update(
            SessionStatusBarProjections {
                context_pressure: Some(ContextPressureProjection {
                    pressure_tokens: Some(1_279),
                    projected_tokens: Some(639),
                    context_window: Some(1_280),
                }),
                ..SessionStatusBarProjections::default()
            },
            WindowStats::default(),
            Locale::En,
        );
        assert_eq!(bar.view(Locale::En).readings(), ["50%"]);

        bar.update(
            SessionStatusBarProjections {
                context_pressure: Some(ContextPressureProjection {
                    pressure_tokens: Some(1_279),
                    projected_tokens: Some(2_000),
                    context_window: Some(1_280),
                }),
                ..SessionStatusBarProjections::default()
            },
            WindowStats::default(),
            Locale::En,
        );
        assert_eq!(bar.view(Locale::En).readings(), ["100%"]);
    }

    #[test]
    fn accumulator_matches_oracle_replacement_and_retry_accounting() {
        let mut accumulator = TokenUsageAccumulator::default();
        accumulator.apply_event(
            "assistant/message",
            &json!({
                "turn": 1,
                "step": 0,
                "usage": {
                    "inputTokens": 9_600,
                    "outputTokens": 500,
                    "cacheReadTokens": 200,
                    "cacheWriteTokens": 100,
                }
            }),
        );
        assert_eq!(accumulator.wire_view().total_prompt_side_for_test(), 9_900);
        accumulator.apply_event(
            "assistant/message",
            &json!({
                "turn": 1,
                "step": 0,
                "stream": [{
                    "type": "chunk",
                    "chunk": {
                        "type": "usage",
                        "usage": { "inputTokens": 10_100, "outputTokens": 550 }
                    }
                }]
            }),
        );
        assert_eq!(accumulator.wire_view().uncached_input_tokens, 10_100);
        assert_eq!(accumulator.wire_view().cache_read_tokens, 0);

        accumulator.apply_event("llm/retry-started", &json!({ "turn": 1, "step": 0 }));
        accumulator.apply_event(
            "assistant/attempt",
            &json!({
                "turn": 1,
                "step": 0,
                "stream": [
                    { "type": "packed", "chunk": { "type": "usage", "usage": { "inputTokens": 999, "outputTokens": 999 } } },
                    { "type": "chunk", "chunk": { "type": "usage", "usage": { "inputTokens": 10_400, "outputTokens": 600 } } }
                ]
            }),
        );
        assert_eq!(accumulator.wire_view().uncached_input_tokens, 20_500);
        assert_eq!(accumulator.wire_view().output_tokens, 1_150);
    }

    trait PromptSideForTest {
        fn total_prompt_side_for_test(&self) -> u64;
    }

    impl PromptSideForTest for TokenUsageWireProjection {
        fn total_prompt_side_for_test(&self) -> u64 {
            self.uncached_input_tokens + self.cache_read_tokens + self.cache_write_tokens
        }
    }

    #[test]
    fn opening_one_control_closes_siblings_and_escape_closes() {
        let mut bar = sample_bar();
        bar.apply(
            SessionStatusBarGesture::Stats(StatsPillGesture::Toggle(StatId::Activity)),
            Locale::En,
        );
        assert_eq!(bar.open(), StatusBarOpen::Activity);
        bar.apply(
            SessionStatusBarGesture::Stats(StatsPillGesture::Toggle(StatId::Usage)),
            Locale::En,
        );
        assert_eq!(bar.open(), StatusBarOpen::Usage);
        bar.apply(
            SessionStatusBarGesture::Context(ContextMeterGesture::Toggle),
            Locale::En,
        );
        assert_eq!(bar.open(), StatusBarOpen::Context);
        bar.apply(
            SessionStatusBarGesture::Context(ContextMeterGesture::Close),
            Locale::En,
        );
        assert_eq!(bar.open(), StatusBarOpen::None);
    }

    #[test]
    fn performance_mode_change_alters_readings_and_closes_popups() {
        let mut bar = sample_bar();
        bar.apply(
            SessionStatusBarGesture::Stats(StatsPillGesture::Toggle(StatId::Usage)),
            Locale::En,
        );
        assert_eq!(bar.open(), StatusBarOpen::Usage);
        bar.set_performance_usage(PerformanceUsageMode::Compact, Locale::En);
        assert_eq!(bar.open(), StatusBarOpen::None);
        assert_eq!(
            bar.view(Locale::En).readings(),
            ["269 tok/s", "Cache hit 99%", "28%"]
        );
    }

    #[test]
    fn expanded_composer_activity_unmounts_context_reading_and_popup() {
        let mut bar = sample_bar();
        assert_eq!(
            bar.view(Locale::En).readings().last(),
            Some(&"28%".to_string())
        );
        bar.apply(
            SessionStatusBarGesture::Context(ContextMeterGesture::Toggle),
            Locale::En,
        );
        assert_eq!(bar.open(), StatusBarOpen::Context);
        bar.set_activity_expanded(true);
        assert_eq!(bar.open(), StatusBarOpen::None);
        assert!(!bar.view(Locale::En).context_visible);
        assert_eq!(
            bar.view(Locale::En).readings().last(),
            Some(&"28.6M tok · Cache hit 99%".to_string())
        );
        bar.set_activity_expanded(false);
        assert!(bar.view(Locale::En).context_visible);
        assert_eq!(bar.open(), StatusBarOpen::None);
    }

    #[test]
    fn losing_a_visible_control_closes_its_popup() {
        let mut bar = sample_bar();
        bar.apply(
            SessionStatusBarGesture::Stats(StatsPillGesture::Toggle(StatId::Usage)),
            Locale::En,
        );
        assert_eq!(bar.open(), StatusBarOpen::Usage);
        bar.update(
            SessionStatusBarProjections {
                session_stats: Some(sample_stats()),
                token_usage: None,
                context_pressure: Some(ContextPressureProjection {
                    pressure_tokens: Some(35_840),
                    projected_tokens: None,
                    context_window: Some(128_000),
                }),
                context_breakdown: None,
            },
            WindowStats::default(),
            Locale::En,
        );
        assert_eq!(bar.open(), StatusBarOpen::None);
    }

    #[test]
    fn frame_decode_discards_unrelated_variable_size_projections() {
        let mut values = BTreeMap::new();
        values.insert(
            "unrelated".to_string(),
            Value::Array((0..1_000).map(|index| json!(index)).collect()),
        );
        values.insert(
            TOKEN_USAGE_KEY.to_string(),
            json!({
                "uncachedInputTokens": 1,
                "outputTokens": 2,
                "cacheReadTokens": 3,
                "cacheWriteTokens": 4,
            }),
        );
        let decoded = SessionStatusBarProjections::from_frame(&values);
        assert_eq!(decoded.token_usage.unwrap().total_tokens_for_test(), 10);
    }

    trait TotalForTest {
        fn total_tokens_for_test(&self) -> u64;
    }

    impl TotalForTest for TokenUsageWireProjection {
        fn total_tokens_for_test(&self) -> u64 {
            self.uncached_input_tokens
                + self.output_tokens
                + self.cache_read_tokens
                + self.cache_write_tokens
        }
    }
}
