//! Native contribution to the existing picker. client-model-select.jsx:36–41,62–103;
//! client-speed-shortcut.jsx:12–46. Menu state belongs to one conversation.
use super::super::{Hero, motion, transport};
use super::t;
use dsh_ui_prelude::{
    ActiveTheme,
    components::truncated,
    hint::{Side, hint},
    icons::icon,
    metrics::radius,
};
use gpui::{AnyElement, App, Context, WeakEntity, Window, div, prelude::*, px, svg};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Capabilities {
    supports_fast: bool,
    supports_ultrafast: bool,
    support_verbosity: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Choices {
    speed_mode: String,
    default_speed: String,
    output_verbosity: String,
    quick_quota_mode: String,
    speed_shortcut: String,
    /// Subscription models left out of the picker.
    pub disabled_models: Vec<String>,
    pub image_shortcut: bool,
    /// Image switches; unknown until the host answers, or without the plugin.
    pub image_generation: Option<bool>,
    pub image_editing: Option<bool>,
    pub image_viewer: Option<bool>,
    pub image_annotations: Option<bool>,
    image_sketch: bool,
    image_sketch_agent: bool,
    composer_predictions: String,
    voice_call: String,
}
impl Choices {
    /// The quota shown beside the model, and whether a call can be started.
    pub fn composer(&self) -> (&str, bool) {
        (&self.quick_quota_mode, self.voice_call == "on")
    }
    /// Whether the composer suggests the next message.
    pub fn predicts(&self) -> bool {
        self.composer_predictions == "on"
    }
    /// Whether the chat has a sketch board.
    pub fn sketches(&self) -> bool {
        self.image_sketch && self.image_editing == Some(true)
    }
    /// Whether the agent may draw on that board.
    pub fn agent_sketches(&self) -> bool {
        self.sketches() && self.image_sketch_agent
    }
}
#[derive(Clone, Default)]
pub(crate) struct Picker {
    pub choices: Choices,
    /// Whether `choices` are this chat's; unread ones are neither shown as
    /// chosen nor changed.
    pub ready: bool,
    pub saving: bool,
    pub pending: Option<Value>,
    pub generation: u64,
    /// The chat the latest read was for.
    session: Option<String>,
    /// Whether the Speed and Output detail columns are open.
    pub expanded: bool,
}
const SPEED: &str = "speedMode";
const DETAIL: &str = "outputVerbosity";
const COLUMN_HEADING: f32 = 20.;
const COLUMN_ROW: f32 = 26.;
const COLUMNS_PAD: f32 = 8.;
/// The sheet's motion.
pub(crate) const SHEET: &str = "codex-options-sheet";
/// Side of a toolbar button.
pub(crate) const TOOL: f32 = 28.;
type Item = (&'static str, &'static str, &'static str);
const SPEED_ITEMS: [Item; 4] = [
    ("default", "speedFollowDefault", "speedFollowDefault"),
    ("standard", "speedStandard", "speedStandardHint"),
    ("fast", "speedFast", "speedFastHint"),
    ("ultrafast", "speedUltrafast", "speedUltrafastHint"),
];
const DETAIL_ITEMS: [Item; 4] = [
    ("default", "verbosityDefault", "verbosityDefaultHint"),
    ("low", "verbosityLow", "verbosityLowHint"),
    ("medium", "verbosityMedium", "verbosityMediumHint"),
    ("high", "verbosityHigh", "verbosityHighHint"),
];
/// A toolbar button of the picker; its colour lives on its mark.
pub(crate) fn tool(id: &'static str, off: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .group(id)
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(TOOL))
        .rounded(px(8.))
        .when(!off, |button| button.cursor_pointer())
        .when(off, |button| button.opacity(0.5))
}
/// The fast-mode lightning: filled yellow while on, an outline while off.
pub(crate) fn bolt(on: bool, size: f32, cx: &App) -> gpui::Svg {
    let theme = cx.theme();
    svg()
        .flex_none()
        .path(if on {
            "picker/bolt-filled.svg"
        } else {
            "picker/bolt.svg"
        })
        .size(px(size))
        .text_color(if !on {
            theme.palette.alias_label_secondary.into()
        } else if theme.appearance.is_dark() {
            gpui::Hsla::from(gpui::rgb(0xfacc15))
        } else {
            gpui::Hsla::from(gpui::rgb(0xeab308))
        })
}
fn field(key: &str) -> (&'static str, [Item; 4]) {
    if key == SPEED {
        ("speedTitle", SPEED_ITEMS)
    } else {
        ("verbosityTitle", DETAIL_ITEMS)
    }
}
impl Capabilities {
    fn allows(&self, id: &str) -> bool {
        match id {
            "fast" => self.supports_fast,
            "ultrafast" => self.supports_ultrafast,
            _ => true,
        }
    }
    fn visible(&self, key: &str) -> bool {
        if key == SPEED {
            self.supports_fast || self.supports_ultrafast
        } else {
            self.support_verbosity
        }
    }
    fn effective<'a>(&self, c: &'a Choices) -> &'a str {
        let s = match c.speed_mode.as_str() {
            "default" | "" => c.default_speed.as_str(),
            s => s,
        };
        if matches!(s, "fast" | "ultrafast") && self.allows(s) {
            s
        } else {
            "standard"
        }
    }
    pub fn fast(&self, picker: &Picker) -> bool {
        self.effective(&picker.choices) != "standard"
    }
    fn options(&self, key: &str) -> usize {
        match key {
            SPEED => 2 + self.supports_fast as usize + self.supports_ultrafast as usize,
            _ => 4,
        }
    }
    /// Height of the sheet with the Speed and Output detail columns.
    fn height(&self) -> f32 {
        [SPEED, DETAIL]
            .into_iter()
            .filter(|key| self.visible(key))
            .map(|key| COLUMN_HEADING + self.options(key) as f32 * COLUMN_ROW + 2. * COLUMNS_PAD)
            .fold(0., f32::max)
    }
    /// The lightning toggle and the button that opens the two columns, for the
    /// picker's toolbar.
    pub fn tools(
        &self,
        model: &str,
        state: &Picker,
        hero: &WeakEntity<Hero>,
        cx: &App,
    ) -> Vec<AnyElement> {
        let p = cx.theme().palette;
        let mut tools = Vec::new();
        if self.visible(SPEED) {
            let fast = self.fast(state);
            let next = self.other_speed(state);
            let owner = hero.clone();
            let help = match self.effective(&state.choices) {
                "ultrafast" => "speedUltrafastHint",
                _ if model == "gpt-6-astra" => "speedFastAstraHint",
                _ if !self.supports_fast => "speedUltrafastHint",
                _ => "speedFastHint",
            };
            let name = match self.effective(&state.choices) {
                "fast" => "speedFast",
                "ultrafast" => "speedUltrafast",
                _ => "speedStandard",
            };
            tools.push(
                tool("codex-fast", state.saving || !state.ready)
                    .child(bolt(fast, 18., cx))
                    .child(
                        hint("codex-fast-tip", t(cx, help), Side::Top)
                            .title(format!("{} · {}", t(cx, "speedTitle"), t(cx, name)))
                            .delay(300)
                            .max_width(300.)
                            .live(),
                    )
                    .when(state.ready && !state.saving, |button| {
                        button.on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            let _ =
                                owner.update(cx, |h, cx| h.choose_codex(SPEED, next, window, cx));
                        })
                    })
                    .into_any_element(),
            );
        }
        if self.visible(SPEED) || self.visible(DETAIL) {
            let open = state.expanded;
            let owner = hero.clone();
            let help = [SPEED, DETAIL]
                .into_iter()
                .filter(|key| self.visible(key))
                .map(|key| {
                    let (title, items) = field(key);
                    format!("{}: {}", t(cx, title), t(cx, self.saved(key, &items, state).1))
                })
                .collect::<Vec<_>>()
                .join(" · ");
            tools.push(
                tool("codex-options", false)
                    .when(open, |button| button.bg(p.alias_interactive_bg_hover))
                    .child(icon("sliders-two-outline").size(16.).color(if open {
                        p.alias_label_primary
                    } else {
                        p.alias_label_secondary
                    }))
                    // The open sheet says the same, right where the tip would be.
                    .when(!open, |button| {
                        button.child(
                            hint("codex-options-tip", help, Side::Top)
                                .delay(300)
                                .max_width(300.)
                                .live(),
                        )
                    })
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        let _ = owner.update(cx, |h, cx| h.open_codex_options(!open, window, cx));
                    })
                    .into_any_element(),
            );
        }
        tools
    }
    /// The row to tick: a speed this model lacks runs as another one, so the
    /// one in effect is named.
    fn saved(&self, key: &str, items: &[Item; 4], state: &Picker) -> Item {
        let value = match (key, state.choices.speed_mode.as_str()) {
            (SPEED, "default" | "") => "default",
            (SPEED, _) => self.effective(&state.choices),
            _ => state.choices.output_verbosity.as_str(),
        };
        *items.iter().find(|item| item.0 == value).unwrap_or(&items[0])
    }
    /// The speed a press on the lightning switches to.
    fn other_speed(&self, state: &Picker) -> &'static str {
        if self.fast(state) {
            "standard"
        } else if self.supports_fast {
            "fast"
        } else {
            "ultrafast"
        }
    }
    /// Speed and Output detail side by side on a sheet that slides up from the
    /// toolbar over the bottom of the model list, so nothing else moves.
    pub fn sheet(
        &self,
        model: &str,
        state: &Picker,
        hero: &WeakEntity<Hero>,
        cx: &App,
    ) -> Option<AnyElement> {
        let height = self.height();
        if height == 0. {
            return None;
        }
        let theme = cx.theme();
        let p = theme.palette;
        let mut columns: Vec<Vec<AnyElement>> = Vec::new();
        for key in [SPEED, DETAIL].into_iter().filter(|key| self.visible(key)) {
            let (title, items) = field(key);
            let saved = if state.ready { self.saved(key, &items, state).0 } else { "" };
            let mut column = vec![
                div()
                    .h(px(COLUMN_HEADING))
                    .px(px(6.))
                    .text_size(px(11.))
                    .line_height(px(16.))
                    .text_color(p.alias_label_tertiary)
                    .child(truncated(t(cx, title)))
                    .into_any_element(),
            ];
            for (id, label, help) in items.into_iter().filter(|item| self.allows(item.0)) {
                let selected = id == saved;
                let owner = hero.clone();
                let help = if id == "fast" && model == "gpt-6-astra" {
                    "speedFastAstraHint"
                } else {
                    help
                };
                column.push(
                    div()
                        .id(label)
                        .relative()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(4.))
                        .h(px(COLUMN_ROW))
                        .px(px(6.))
                        .rounded(px(7.))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(if selected {
                            p.alias_label_primary
                        } else {
                            p.alias_label_secondary
                        })
                        .child(truncated(t(cx, label)))
                        .when(selected, |row| {
                            row.child(icon("check-outline").size(13.).color(p.alias_label_primary))
                        })
                        .child(
                            hint(format!("codex-{label}"), t(cx, help), Side::Top)
                                .delay(300)
                                .max_width(300.)
                                .live(),
                        )
                        .when(!state.ready, |row| row.opacity(0.5))
                        .when(state.ready && !state.saving, |row| {
                            row.cursor_pointer()
                                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                                .on_click(move |_, window, cx| {
                                    cx.stop_propagation();
                                    let _ = owner
                                        .update(cx, |h, cx| h.choose_codex(key, id, window, cx));
                                })
                        })
                        .into_any_element(),
                );
            }
            columns.push(column);
        }
        let open = state.expanded;
        let owner = hero.clone();
        let fill = gpui::Rgba { a: 1., ..p.menu_surface_fill };
        let shade = gpui::black().opacity(if theme.appearance.is_dark() { 0.38 } else { 0.12 });
        Some(motion::sprung(SHEET, if open { 1. } else { 0. }, 0.42, move |shown| {
            if shown < 0.002 {
                return div().into_any_element();
            }
            let columns = columns.into_iter().map(|rows| {
                let rows = rows.into_iter().enumerate().map(|(at, row)| {
                    let shown = arrived(shown, at);
                    div().relative().top(px(10. * (1. - shown))).opacity(shown).child(row)
                });
                div().flex_1().min_w_0().flex().flex_col().children(rows)
            });
            div()
                .absolute()
                .inset_0()
                .overflow_hidden()
                .child(
                    div()
                        .id("codex-options-shade")
                        .absolute()
                        .inset_0()
                        .rounded_t(px(radius::LG))
                        .bg(shade.opacity(shown))
                        .when(open, |cover| {
                            cover.occlude().on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                let _ = owner.update(cx, |h, cx| h.open_codex_options(false, window, cx));
                            })
                        }),
                )
                .child(
                    div()
                        .debug_selector(|| "codex-options-sheet".into())
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(px(-height * (1. - shown)))
                        .h(px(height))
                        .occlude()
                        .flex()
                        .gap(px(6.))
                        .px(px(8.))
                        .py(px(COLUMNS_PAD))
                        .rounded_t(px(14.))
                        .bg(fill)
                        .border_t_1()
                        .border_color(p.alias_border_l2)
                        .children(columns),
                )
                .into_any_element()
        }))
    }
    pub fn shortcut(
        &self,
        state: &Picker,
        locked: bool,
        hero: &WeakEntity<Hero>,
        cx: &App,
    ) -> Option<AnyElement> {
        let style = state.choices.speed_shortcut.as_str();
        if !self.supports_fast || !matches!(style, "icon" | "hover" | "label") {
            return None;
        }
        let p = cx.theme().palette;
        let speed = self.effective(&state.choices);
        let fast = speed != "standard";
        let next = if fast { "standard" } else { "fast" };
        let label = t(
            cx,
            match speed {
                "fast" => "speedFast",
                "ultrafast" => "speedUltrafast",
                _ => "speedStandard",
            },
        );
        let owner = hero.clone();
        let mut help = format!(
            "{} · {} → {}",
            t(cx, "speedTitle"),
            label,
            t(cx, if fast { "speedStandard" } else { "speedFast" })
        );
        if !fast {
            help = format!("{help} · {}", t(cx, "speedFastHint"));
        }
        Some(
            div()
                .id("codex-speed-toggle")
                .relative()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .h(px(27.))
                .min_w(px(25.))
                .px(px(4.))
                .rounded(px(6.))
                .text_size(px(12.))
                .text_color(if fast {
                    p.alias_label_primary
                } else {
                    p.alias_label_secondary
                })
                .hit_slop(px(dsh_ui_prelude::touch::pick(0., 6.)), dsh_ui_prelude::touch::slop(27.))
                .when(style == "hover" && !fast && !dsh_ui_prelude::touch::is(), |s| {
                    s.invisible().group_hover("codex-chip", |s| s.visible())
                })
                .map(|button| {
                    if style == "label" {
                        button
                            .when(fast, |button| button.font_weight(gpui::FontWeight::MEDIUM))
                            .child(label)
                    } else {
                        button.child(bolt(fast, 15., cx))
                    }
                })
                .child(hint("codex-speed-tip", help, Side::Top).delay(300).max_width(300.).live())
                .when(!locked && state.ready && !state.saving, |s| {
                    s.cursor_pointer()
                        .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            let _ =
                                owner.update(cx, |h, cx| h.choose_codex(SPEED, next, window, cx));
                        })
                })
                .into_any_element(),
        )
    }
}
/// How far row `at` of the sheet has arrived: later rows follow the earlier.
fn arrived(shown: f32, at: usize) -> f32 {
    const LAG: f32 = 0.09;
    ((shown - LAG * at as f32) / (1. - 5. * LAG)).clamp(0., 1.)
}
impl Hero {
    pub(crate) fn open_codex_options(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.turn.codex_picker.expanded = open;
        self.sync_composer(window, cx);
        cx.notify();
    }
    fn choose_codex(
        &mut self,
        field: &'static str,
        value: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.turn.codex_picker.saving {
            return;
        }
        self.turn.codex_picker.pending = Some(json!({(field):value}));
        if self.turn.session.is_none() {
            self.ensure_composer_session(window, cx);
        } else {
            self.sync_codex_choices(window, cx);
        }
    }
    pub(crate) fn sync_codex_choices(&mut self, window: &Window, cx: &mut Context<Self>) {
        let state = &mut self.turn.codex_picker;
        if state.saving {
            return;
        }
        let session = self.turn.session.clone();
        state.ready &= state.session == session;
        state.session = session.clone();
        let patch = state.pending.take();
        let writing = patch.is_some();
        state.saving = writing;
        state.generation += 1;
        let generation = state.generation;
        cx.spawn_in(window, async move |this, cx| {
            let method = if writing {
                "codexSubscription/preferences.update"
            } else {
                "codexSubscription/preferences.status"
            };
            let result = transport::unary::<Value>(
                method,
                json!({"payload":{"sessionId":session,"patch":patch}}),
            )
            .await;
            let choices = result
                .ok()
                .filter(|v| v["ok"] == true)
                .and_then(|v| serde_json::from_value::<Choices>(v["value"].clone()).ok());
            let _ = this.update_in(cx, |h, window, cx| {
                if h.turn.session != session || h.turn.codex_picker.generation != generation {
                    return;
                }
                h.turn.codex_picker.saving = false;
                if let Some(choices) = choices {
                    h.quota_mode(choices.quick_quota_mode.clone(), window, cx);
                    h.subscription.voice.on = choices.voice_call == "on";
                    h.turn.codex_picker.choices = choices;
                    h.turn.codex_picker.ready = true;
                    h.save_sidebar_snapshot(cx);
                } else if writing {
                    h.show_warning_toast(t(cx, "preferenceFailed").into(), window, cx);
                }
                h.predict(window, cx);
                h.sync_composer(window, cx);
                cx.notify();
                if writing {
                    h.send_queued_prompt(window, cx);
                }
            });
        })
        .detach();
    }
}
#[test]
fn only_catalog_supported_controls_are_offered() {
    let mut caps = Capabilities::default();
    let mut state = Picker::default();
    assert_eq!(caps.height(), 0.);
    caps.supports_ultrafast = true;
    assert!(caps.visible(SPEED) && !caps.allows("fast") && !caps.visible(DETAIL));
    state.choices.speed_mode = "default".into();
    state.choices.default_speed = "ultrafast".into();
    assert!(caps.fast(&state));
    caps.supports_ultrafast = false;
    caps.support_verbosity = true;
    assert!(!caps.fast(&state) && caps.visible(DETAIL));
}
#[test]
fn a_speed_the_model_lacks_ticks_the_one_in_effect() {
    let caps = Capabilities { supports_ultrafast: true, ..Default::default() };
    let mut state = Picker::default();
    let ticked = |state: &Picker| caps.saved(SPEED, &SPEED_ITEMS, state).0;
    state.choices.speed_mode = "fast".into();
    assert_eq!(ticked(&state), "standard");
    state.choices.speed_mode = "default".into();
    assert_eq!(ticked(&state), "default");
    state.choices.speed_mode = "ultrafast".into();
    assert_eq!(ticked(&state), "ultrafast");
}
#[test]
fn the_lightning_switches_between_standard_and_the_fast_tier() {
    let mut caps = Capabilities {
        supports_fast: true,
        support_verbosity: true,
        ..Default::default()
    };
    let mut state = Picker::default();
    assert_eq!(caps.other_speed(&state), "fast");
    state.choices.speed_mode = "fast".into();
    assert_eq!(caps.other_speed(&state), "standard");
    state.choices.speed_mode = "standard".into();
    caps.supports_fast = false;
    caps.supports_ultrafast = true;
    assert_eq!(caps.other_speed(&state), "ultrafast");
    // The sheet is as tall as the longer column, and fits over the shortest list.
    assert_eq!(caps.height(), COLUMN_HEADING + 4. * COLUMN_ROW + 2. * COLUMNS_PAD);
}
#[test]
fn the_rows_of_the_sheet_arrive_one_after_another() {
    assert!((0..5).all(|at| arrived(0., at) == 0. && arrived(1., at) == 1.));
    assert!((1..5).all(|at| arrived(0.5, at) < arrived(0.5, at - 1)));
}
