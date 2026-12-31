//! Native GPUI renderings of `AgentPresetLabel`, `CreatePluginMenuItem`,
//! `AgentPresetSeat`, `AgentPresetSection` and `PresetGuideDialog`.
//!
//! Views take snapshots and callbacks only (the slot `inject` face); the
//! controllers owning roster reads and Host writes live outside this unit.

use dsh_ui_prelude::menu_style::{self, MenuStyle};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{
    self, Animation, AnimationExt, AnyElement, App, Context, Entity, FocusHandle, Focusable,
    KeyDownEvent, ScrollHandle, SharedString, Window, div, px, relative,
};
use dsh_ui_prelude::metrics::{motion, radius};
use dsh_ui_prelude::morph::morph;
use dsh_ui_prelude::{ActiveTheme, Elevation, FocusRing, InputModality, icon};

use super::copy::AgentPresetCopy;
use super::model::{self, *};
use super::style;

/// Callback with no argument (`load`, `closeView`, `introduced`, `startCreatorDraft`).
pub type Action = Rc<dyn Fn(&mut Window, &mut App)>;
/// Callback over a preset id (`select`, `view`, `makeDefault`).
pub type IdAction = Rc<dyn Fn(&str, &mut Window, &mut App)>;

#[derive(Clone)]
struct TextTooltip(SharedString);

impl Render for TextTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .max_w(px(360.0))
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(radius::SM))
            .bg(p.alias_tooltip_bg)
            .text_color(p.alias_tooltip_label)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .child(self.0.clone())
    }
}

fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| TextTooltip(text.clone())).into()
}

/// Browser-flowed description text and whether it needs a fifth visual line.
/// Normal whitespace collapsing is part of the oracle rendering even though
/// the untruncated source string remains available for the hover tooltip.
fn clamp_description_text(text: &str, width: f32, window: &mut Window) -> (String, bool) {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() || width <= 0.0 {
        return (text, false);
    }
    let font_size = px(style::section::DESC_FONT);
    let text_system = window.text_system().clone();
    let text_style = window.text_style().clone();
    let run = text_style.to_run(text.len());
    let Ok(lines) = text_system.shape_text(
        SharedString::from(text.clone()),
        font_size,
        &[run],
        Some(px(width)),
        None,
    ) else {
        return (text, false);
    };
    let visual_lines = lines
        .iter()
        .map(|line| line.wrap_boundaries().len() + 1)
        .sum::<usize>();
    if visual_lines <= style::section::DESC_LINES {
        return (text, false);
    }
    let Some(line) = lines.first() else {
        return (text, false);
    };
    let Some(fourth_line_boundary) = line.wrap_boundaries().get(style::section::DESC_LINES - 2)
    else {
        return (text, false);
    };
    let Some(fourth_line_start) = line
        .runs()
        .get(fourth_line_boundary.run_ix)
        .and_then(|run| run.glyphs.get(fourth_line_boundary.glyph_ix))
        .map(|glyph| glyph.index)
    else {
        return (text, false);
    };
    let tail = &text[fourth_line_start..];
    let mut byte_boundaries = tail
        .char_indices()
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    byte_boundaries.push(tail.len());
    let measure_width = |end: usize| {
        let candidate = format!("{}…", &tail[..end].trim_end());
        let run = text_style.to_run(candidate.len());
        text_system
            .shape_text(SharedString::from(candidate), font_size, &[run], None, None)
            .ok()
            .and_then(|lines| lines.first().map(|line| line.width()))
            .unwrap_or(px(f32::MAX))
    };
    let mut low = 0;
    let mut high = byte_boundaries.len() - 1;
    let mut best = 0;
    while low <= high {
        let middle = (low + high) / 2;
        if measure_width(byte_boundaries[middle]) <= px(width) {
            best = byte_boundaries[middle];
            low = middle + 1;
        } else if middle == 0 {
            break;
        } else {
            high = middle - 1;
        }
    }
    (
        format!(
            "{}{}…",
            &text[..fourth_line_start],
            &tail[..best].trim_end()
        ),
        true,
    )
}

/// Session-header label; `row_width` is the enclosing title row (container query).
pub fn header_label(
    preset: Option<&str>,
    roster: &AgentPresetSettingsState,
    row_width: f32,
    copy: &AgentPresetCopy,
    cx: &App,
) -> Option<AnyElement> {
    let (text, title) = model::header_label(preset, &roster.options, copy)?;
    if !style::label::visible(row_width) {
        return None;
    }
    let p = cx.theme().palette;
    Some(
        div()
            .id("agent-preset-label")
            .flex()
            .items_center()
            .gap(px(style::label::GAP))
            .max_w(px(style::label::MAX_WIDTH))
            .h(px(style::label::HEIGHT))
            .pr(px(2.0))
            .rounded(px(radius::XS))
            // `--dsw-alias-fill-tsp-secondary` is undefined in the oracle theme,
            // so the declaration computes to the transparent initial background.
            .text_size(px(style::label::FONT))
            .line_height(px(style::label::HEIGHT))
            .text_color(p.alias_label_tertiary)
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .tooltip(tooltip(title))
            .child(
                icon("agent-preset-outline")
                    .size(style::label::ICON)
                    .color(p.alias_label_tertiary),
            )
            .child(morph("agent-preset-label-name", text))
            .into_any_element(),
    )
}

/// `plugins.add.actions` item: closes the menu (`on_dismiss`) before entering Creator.
pub fn create_plugin_menu_item(
    roster: &AgentPresetSettingsState,
    copy: &AgentPresetCopy,
    on_dismiss: Action,
    start_creator_draft: Action,
    cx: &App,
) -> AnyElement {
    let (enabled, description) = create_plugin_item(roster, copy);
    let p = cx.theme().palette;
    let item = div()
        .id("create-plugin")
        .flex()
        .items_center()
        .gap(px(10.0))
        .h(px(72.0))
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(radius::MD))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(p.alias_label_primary)
        .when(!enabled, |item| item.opacity(0.4))
        .child(
            icon("agent-preset-outline")
                .size(14.0)
                .color(p.alias_menu_icon),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .min_w_0()
                .child(copy.t("createPlugin"))
                .child(
                    div()
                        .id("create-plugin-description")
                        .max_h(px(36.0))
                        .line_clamp(2)
                        .overflow_hidden()
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_secondary)
                        .tooltip(tooltip(description.clone()))
                        .child(description),
                ),
        );
    if !enabled {
        return item.cursor_default().into_any_element();
    }
    item.cursor_pointer()
        .hover(move |s| s.bg(p.alias_interactive_bg_hover))
        .on_click(move |_, window, cx| {
            on_dismiss(window, cx);
            start_creator_draft(window, cx);
        })
        .into_any_element()
}

/// Inject face of the hero chip (`AgentPresetSeatInjected`).
#[derive(Clone)]
pub struct SeatActions {
    pub load: Action,
    /// Stage one preset; resolves to the refusal reason, surfaced through [`AgentPresetSeatState::error`].
    pub select: IdAction,
    pub dismiss_refusal: Rc<dyn Fn(&SeatError, &mut Window, &mut App)>,
    pub introduced: Action,
}

/// The started-session seat uses the same picker, opening above the tool row.
struct ComposerSeat {
    width: f32,
    notice: Option<(Action, Action)>,
}

/// Preset chip with its menu, introduce cue and refusal Toast.
pub struct AgentPresetSeatView {
    composer: Option<ComposerSeat>,
    state: AgentPresetSeatState,
    developer_tools: bool,
    /// Whether this seat's session is retained by the main view (or unbound).
    main: bool,
    copy: AgentPresetCopy,
    actions: SeatActions,
    open: bool,
    highlighted: Option<usize>,
    introducing: Option<u64>,
    toast: Option<(u64, SeatError)>,
    seq: u64,
    reduced_motion: bool,
    focus: FocusHandle,
    /// Where the chip was last painted; its own click closes the menu.
    chip: Rc<Cell<gpui::Bounds<gpui::Pixels>>>,
}

impl AgentPresetSeatView {
    pub fn new(
        copy: AgentPresetCopy,
        actions: SeatActions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        (actions.load)(window, cx);
        Self {
            composer: None,
            state: AgentPresetSeatState::default(),
            developer_tools: true,
            main: true,
            copy,
            actions,
            open: false,
            highlighted: None,
            introducing: None,
            toast: None,
            seq: 0,
            reduced_motion: false,
            focus: cx.focus_handle(),
            chip: Rc::default(),
        }
    }

    /// The texts in the interface language, which may change while this lives.
    pub fn set_copy(&mut self, copy: AgentPresetCopy, cx: &mut Context<Self>) {
        self.copy = copy;
        cx.notify();
    }

    /// Refresh a started-session chip without replaying a new-session introduction.
    pub fn set_composer(
        &mut self,
        copy: AgentPresetCopy,
        state: &AgentPresetSeatState,
        developer_tools: bool,
        width: f32,
        notice: Option<(Action, Action)>,
        cx: &mut Context<Self>,
    ) {
        if self.developer_tools != developer_tools || self.state.options != state.options {
            self.open = false;
        }
        self.copy = copy;
        if self.state != *state {
            self.state.clone_from(state);
        }
        self.developer_tools = developer_tools;
        self.composer = Some(ComposerSeat { width, notice });
        cx.notify();
    }

    /// `prefers-reduced-motion: reduce` skips the introduce run.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
    }

    pub fn set_main(&mut self, main: bool, cx: &mut Context<Self>) {
        self.main = main;
        cx.notify();
    }

    /// Publish a new seat snapshot and Coding Tools value, replaying the renderer effects.
    pub fn update(
        &mut self,
        state: AgentPresetSeatState,
        developer_tools: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let options_before = seat_options(&self.state, self.developer_tools).len();
        if state.error != self.state.error {
            self.toast = match &state.error {
                Some(error @ SeatError::Refused { .. }) => {
                    self.seq += 1;
                    Some((self.seq, error.clone()))
                }
                _ => None,
            };
            if let Some((seq, error)) = self.toast.clone() {
                cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(intro::REFUSAL_HOLD).await;
                    this.update_in(cx, |this, window, cx| {
                        if this.toast.as_ref().is_some_and(|(s, _)| *s == seq) {
                            this.toast = None;
                            (this.actions.dismiss_refusal)(&error, window, cx);
                            cx.notify();
                        }
                    })
                    .ok();
                })
                .detach();
            }
        }
        let options_after = seat_options(&state, developer_tools).len();
        if developer_tools != self.developer_tools || options_after != options_before {
            self.open = false;
        }
        self.state = state;
        self.developer_tools = developer_tools;
        self.arm_intro(window, cx);
        cx.notify();
    }

    fn arm_intro(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.state.introduce || !seat_ready(&self.state) || self.introducing.is_some() {
            return;
        }
        let count = seat_label(&self.state, &self.copy).chars().count();
        if count == 0 || self.reduced_motion {
            (self.actions.introduced)(window, cx);
            return;
        }
        self.seq += 1;
        let run = self.seq;
        self.introducing = Some(run);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(intro::total(count)).await;
            this.update_in(cx, |this, window, cx| {
                if this.introducing == Some(run) {
                    this.introducing = None;
                    (this.actions.introduced)(window, cx);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn label_element(&self, label: String) -> AnyElement {
        let Some(run) = self.introducing else {
            // A short label never needs truncation; the probing truncator
            // otherwise settles on the narrowest candidate inside a
            // max-content chip.
            if label.chars().count() <= 24 {
                return div()
                    .flex_none()
                    .whitespace_nowrap()
                    .child(morph("agent-preset-name", label))
                    .into_any_element();
            }
            return div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(morph("agent-preset-name", label))
                .into_any_element();
        };
        let chars: Vec<char> = label.chars().collect();
        let count = chars.len();
        div()
            .flex()
            .min_w_0()
            .overflow_hidden()
            .children(
                chars
                    .into_iter()
                    .enumerate()
                    .map(move |(index, character)| {
                        let delay = intro::char_delay_ms(index, count);
                        let total = delay + intro::CHAR_FADE_MS as f32;
                        div()
                            .relative()
                            .whitespace_nowrap()
                            .child(character.to_string())
                            .with_animation(
                                ("seat-char", run as usize * 4096 + index),
                                Animation::new(Duration::from_secs_f32(total / 1000.0)),
                                move |el, t| {
                                    let local = ((t * total - delay) / intro::CHAR_FADE_MS as f32)
                                        .clamp(0.0, 1.0);
                                    // `ease-out`.
                                    let eased = motion::cubic_bezier((0.0, 0.0, 0.58, 1.0), local);
                                    el.opacity(eased)
                                        .top(px(intro::CHAR_RISE_PX * (1.0 - eased)))
                                },
                            )
                    }),
            )
            .into_any_element()
    }
}

impl Focusable for AgentPresetSeatView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for AgentPresetSeatView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(catalog) = cx.try_global::<dsh_ui_prelude::Catalog>() {
            self.copy = AgentPresetCopy::new(catalog.locale());
        }
        let p = cx.theme().palette;
        let mut root = div().relative().flex().flex_col();
        if let Some((_, SeatError::Refused { preset, reason })) = &self.toast {
            let name = preset_display_text(
                &preset.id,
                preset.name.as_deref(),
                preset.description.as_deref(),
                &self.copy,
            )
            .name;
            root = root.child(
                div()
                    .absolute()
                    .bottom(relative(1.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(16.0))
                    .py(px(10.0))
                    .rounded(px(radius::MD))
                    .bg(p.alias_toast_bg)
                    .text_color(p.alias_toast_label)
                    .text_size(px(14.0))
                    .child(
                        icon("warning-outline")
                            .size(16.0)
                            .color(p.alias_toast_label),
                    )
                    .child(
                        self.copy
                            .t_with("switchRefused", &[("name", &name), ("reason", reason)]),
                    ),
            );
        }
        if !self.main || !seat_ready(&self.state) {
            return root;
        }
        let options = seat_options(&self.state, self.developer_tools);
        let expanded = self.open && !options.is_empty();
        let disabled = self.state.busy || options.is_empty();
        let label = seat_label(&self.state, &self.copy);
        let composer = self.composer.is_some();
        let compact = self.composer.as_ref().is_some_and(|seat| seat.width <= 620.);
        let ink = if composer { p.alias_label_secondary } else { p.alias_label_primary };
        let title = if composer && self.state.error.is_none() {
            let hint = self.copy.t("composerSeatHint");
            let name = self.copy.t_with("composerSeatLabel", &[("name", &label)]);
            if compact { format!("{name} — {hint}") } else { hint.to_string() }
        } else {
            seat_title(&self.state, &self.copy)
        };
        let mut glyph = div().flex_none().child(
            icon("agent-preset-outline")
                .size(style::seat::ICON)
                .color(ink),
        );
        if let Some(run) = self.introducing {
            // `seat-icon-in`: opacity 0 → 1 and scale 0.5 → 1 about the center.
            let color = p.alias_label_primary;
            let side = style::seat::ICON;
            glyph = div().child(
                div()
                    .flex_none()
                    .size(px(side))
                    .flex()
                    .items_center()
                    .justify_center()
                    .with_animation(
                        ("seat-icon", run as usize),
                        Animation::new(Duration::from_millis(intro::TEXT_DELAY_MS))
                            .with_easing(|t| motion::cubic_bezier(intro::ICON_EASE, t)),
                        move |el, t| {
                            el.opacity(t).child(
                                icon("agent-preset-outline")
                                    .size(side * (0.5 + 0.5 * t))
                                    .color(color),
                            )
                        },
                    ),
            );
        }
        let chip = div()
            .id(if composer { "agent-preset-composer-seat" } else { "agent-preset-seat" })
            .track_focus(&self.focus)
            .focus_ring(cx)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(style::seat::GAP))
            .min_w(px(style::seat::ANCHOR_MIN))
            .max_w(px(style::seat::MAX_WIDTH))
            .min_h(px(style::seat::MIN_HEIGHT))
            .px(px(style::seat::PAD_X))
            .when(composer, |s| s.min_w_0().max_w(px(220.)).pl(px(12.)).pr(px(4.)))
            .rounded(px(radius::SM))
            .text_size(px(style::seat::FONT))
            .line_height(px(style::seat::LINE))
            .font_weight(gpui::FontWeight::MEDIUM)
            .whitespace_nowrap()
            .text_color(if disabled {
                p.alias_label_dimmed
            } else {
                ink
            })
            .when(expanded, |el| el.bg(p.alias_interactive_bg_hover))
            .tooltip(tooltip(title))
            .child(glyph)
            .when(!compact, |el| el.child(self.label_element(label)))
            .child(
                icon("chevron-down-outline")
                    .size(style::seat::CHEVRON)
                    .color(p.alias_label_caption),
            );
        let chip = if disabled {
            chip.cursor_default()
        } else {
            chip.cursor_pointer()
                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                .on_click(cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus);
                    this.highlighted = None;
                    this.open = !this.open;
                    cx.notify();
                }))
        };
        let painted = self.chip.clone();
        root = root.child(
            div().relative().child(chip).child(
                gpui::canvas(|_, _, _| (), move |bounds, (), _, _| painted.set(bounds))
                    .absolute()
                    .inset_0(),
            ),
        );
        if !expanded && let Some(ComposerSeat { width, notice: Some((dismiss, yield_editor)) }) = &self.composer {
            root = root.child(gpui::deferred(composer_notice(
                *width, self.copy, dismiss.clone(), yield_editor.clone(), cx,
            )));
        }
        if expanded {
            let current = self.state.current.clone();
            let menu_width = self.composer.as_ref().map_or(style::seat::ITEM_MAX + 60., |seat| {
                seat.width.clamp(100., style::seat::ITEM_MAX + 60.)
            });
            let place = style::seat::menu_place(self.chip.get(), menu_width, window.viewport_size());
            let menu_width = if composer { menu_width } else { place.width };
            let menu = div()
                .id("agent-preset-menu")
                .absolute()
                .when(!composer, |s| {
                    let s = if place.above {
                        s.bottom(relative(1.0)).mb(px(menu_style::ANCHOR))
                    } else {
                        s.top(relative(1.0)).mt(px(menu_style::ANCHOR))
                    };
                    s.ml(px(place.shift)).max_h(px(place.height)).overflow_y_scroll()
                })
                .when(composer, |s| s.bottom(relative(1.0)).mb(px(menu_style::ANCHOR))
                    .max_h(px(380.)).overflow_y_scroll())
                .left_0()
                .menu_card()
                .w(px(menu_width))
                .when(self.composer.as_ref().is_some_and(|seat| seat.width <= 460.), |s| s.ml(px(-94.)))
                .backdrop_filter(px(40.0), 1.5)
                .bg(p.alias_bg_layer_3)
                .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
                .occlude()
                .on_mouse_down_out(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    if !this.chip.get().contains(&event.position) {
                        this.open = false;
                        cx.notify();
                    }
                }))
                .children(options.into_iter().enumerate().map(|(index, option)| {
                    let text = preset_display_text(
                        &option.id,
                        option.name.as_deref(),
                        option.description.as_deref(),
                        &self.copy,
                    );
                    let selected = option.id == current;
                    let id = option.id.clone();
                    div()
                        .id(SharedString::from(format!("preset-{}", option.id)))
                        .menu_row()
                        .when(self.highlighted == Some(index), |s| s.bg(p.alias_interactive_bg_hover))
                        .w_full()
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_none()
                                .w(px(menu_width - 60.))
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .line_height(px(20.0))
                                        .text_color(p.alias_label_primary)
                                        .child(text.name),
                                )
                                .child(
                                    div()
                                        .text_size(px(style::seat::ITEM_DESC_FONT))
                                        .line_height(px(style::seat::ITEM_DESC_LINE))
                                        .text_color(p.alias_label_caption)
                                        .whitespace_normal()
                                        .child(text.description.unwrap_or_else(|| {
                                            self.copy.t("noDescription").to_string()
                                        })),
                                ),
                        )
                        .when(selected, |row| {
                            row.child(
                                icon("check-outline")
                                    .size(14.0)
                                    .color(p.alias_label_primary),
                            )
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open = false;
                            (this.actions.select)(&id, window, cx);
                            cx.notify();
                        }))
                }));
            root = root.child(gpui::deferred(dsh_ui_prelude::surface::surface("agent-preset-menu", dsh_ui_prelude::surface::From::Pointer, menu)));
        }
        root.on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if this.state.busy || !this.focus.is_focused(window) { return; }
            let rows = seat_options(&this.state, this.developer_tools);
            if rows.is_empty() { return; }
            let current = || rows.iter().position(|row| row.id == this.state.current).unwrap_or(0);
            match event.keystroke.key.as_str() {
                "escape" if this.open => this.open = false,
                "enter" | "space" if this.open => {
                    this.open = false;
                    if let Some(row) = rows.get(this.highlighted.unwrap_or_else(current)) {
                        (this.actions.select)(&row.id, window, cx);
                    }
                }
                "enter" | "space" => {
                    this.highlighted = Some(current());
                    this.open = true;
                }
                key @ ("down" | "up") => {
                    let at = this.highlighted.unwrap_or_else(current);
                    let step = if key == "down" { 1 } else { rows.len() - 1 };
                    this.highlighted = Some(if this.open { (at + step) % rows.len() } else { at });
                    this.open = true;
                }
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
        }))
    }
}

/// A click on the guidance yields to the editor; its close action is permanent.
fn composer_notice(
    width: f32,
    copy: AgentPresetCopy,
    dismiss: Action,
    yield_editor: Action,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let brand = p.alias_state_business_primary;
    let escape = dismiss.clone();
    let edge = gpui::Rgba { a: 0.3, ..brand };
    let arrow = gpui::canvas(|_, _, _| (), move |bounds, (), window, _| {
        let at = |x, y| bounds.origin + gpui::point(px(x), px(y));
        for (mut path, fill, color) in [
            (gpui::PathBuilder::fill(), true, p.specific_input_major),
            (gpui::PathBuilder::stroke(px(1.)), false, edge),
        ] {
            path.move_to(at(0., 0.5));
            path.arc_to(gpui::point(px(4.), px(4.)), px(0.), false, true, at(2.828, 1.672));
            path.line_to(at(6.586, 5.43));
            path.arc_to(gpui::point(px(2.), px(2.)), px(0.), false, false, at(9.414, 5.43));
            path.line_to(at(13.172, 1.672));
            path.arc_to(gpui::point(px(4.), px(4.)), px(0.), false, true, at(16., 0.5));
            if fill { path.line_to(at(16., 0.)); path.line_to(at(0., 0.)); path.close(); }
            if let Ok(path) = path.build() { window.paint_path(path, color); }
        }
    }).absolute().top(relative(1.)).left(px(if width <= 460. { 111. } else { 134. }))
        .w(px(16.)).h(px(7.));
    div()
        .id("composer-preset-notice")
        .absolute().bottom(relative(1.)).mb(px(12.)).left(relative(0.5))
        .ml(px(if width <= 460. { -119. } else { -142. }))
        .w(px(width.clamp(1., 284.))).p(px(16.)).flex().gap(px(6.))
        .rounded(px(radius::XL)).bg(p.specific_input_major)
        .shadow(cx.theme().elevation_soft(edge))
        .child(arrow)
        .whitespace_normal().occlude()
        .on_click(move |_, window, cx| yield_editor(window, cx))
        .child(div().mt(px(3.)).flex_none().child(icon("agent-preset-outline").size(16.).color(brand)))
        .child(div().min_w_0().flex_1().flex().flex_col().gap(px(6.))
            .child(div().pr(px(16.)).text_color(p.alias_label_primary).text_size(px(14.))
                .line_height(px(22.)).font_weight(gpui::FontWeight::MEDIUM).child(copy.t("composerNoticeTitle")))
            .child(div().text_color(p.alias_label_secondary).text_size(px(12.)).line_height(px(18.))
                .child(copy.t("composerNoticeBody"))))
        .child(div().id("composer-preset-notice-close").focusable().focus_ring(cx)
            .absolute().top(px(6.)).right(px(6.)).size(px(24.)).rounded(px(radius::SM))
            .flex().items_center().justify_center().cursor_pointer()
            .tooltip(tooltip(copy.t("close"))).hover(move |s| s.bg(p.alias_interactive_bg_hover))
            .on_click(move |_, window, cx| { cx.stop_propagation(); dismiss(window, cx); })
            .on_key_down(move |event, window, cx| {
                if matches!(event.keystroke.key.as_str(), "escape" | "enter" | "space") {
                    cx.stop_propagation();
                    escape(window, cx);
                }
            })
            .child(icon("close-outline").size(10.).color(p.alias_label_caption)))
        .into_any_element()
}

/// Inject face of the settings section (`AgentPresetSectionInjected`).
#[derive(Clone)]
pub struct SectionActions {
    pub load: Action,
    pub view: IdAction,
    pub close_view: Action,
    pub make_default: IdAction,
    /// Absent without a conversation flow.
    pub start_creator_draft: Option<Action>,
    /// The settings shell's `close`.
    pub close_settings: Action,
}

/// Settings › Agent presets.
pub struct AgentPresetSectionView {
    state: AgentPresetSectionState,
    developer_tools: bool,
    /// `(pointer: coarse)` removes the four-line clamp.
    coarse_pointer: bool,
    copy: AgentPresetCopy,
    actions: SectionActions,
    width: f32,
    guide: Option<(PresetGuide, Entity<PresetGuideDialog>)>,
    view_trigger: Option<FocusHandle>,
    card_focus: Vec<(String, FocusHandle, FocusHandle)>,
    viewer_focus: FocusHandle,
    viewer_scroll: ScrollHandle,
    keepalive: Vec<Box<dyn std::any::Any>>,
}

impl AgentPresetSectionView {
    pub fn new(
        copy: AgentPresetCopy,
        actions: SectionActions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        (actions.load)(window, cx);
        Self {
            state: AgentPresetSectionState::default(),
            developer_tools: true,
            coarse_pointer: dsh_ui_prelude::touch::is(),
            copy,
            actions,
            width: style::section::MAX_WIDTH,
            guide: None,
            view_trigger: None,
            card_focus: Vec::new(),
            viewer_focus: cx.focus_handle(),
            viewer_scroll: ScrollHandle::new(),
            keepalive: Vec::new(),
        }
    }

    /// The texts in the interface language, which may change while this lives.
    pub fn set_copy(&mut self, copy: AgentPresetCopy) {
        self.copy = copy;
    }

    pub fn update(
        &mut self,
        state: AgentPresetSectionState,
        developer_tools: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opened = self.state.view.is_none() && state.view.is_some();
        // Focus handles belong to live roster cards. Custom presets may be
        // renamed or removed across reloads; retaining their handles would
        // grow this view without bound even though the live roster is bounded.
        self.card_focus
            .retain(|(id, _, _)| state.rows.iter().any(|row| &row.id == id));
        self.state = state;
        self.developer_tools = developer_tools;
        if opened {
            window.focus(&self.viewer_focus);
        }
        cx.notify();
    }

    /// Retain integration subscriptions/tasks for this view's lifetime.
    pub fn hold(&mut self, value: Box<dyn std::any::Any>) {
        self.keepalive.push(value);
    }

    pub fn set_width(&mut self, width: f32, coarse_pointer: bool, cx: &mut Context<Self>) {
        self.width = width.min(style::section::MAX_WIDTH);
        self.coarse_pointer = coarse_pointer;
        cx.notify();
    }

    /// Leaving Settings clears the viewer (the unmount effect).
    pub fn unmount(&mut self, window: &mut Window, cx: &mut App) {
        (self.actions.close_view)(window, cx);
    }

    fn close_viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.actions.close_view)(window, cx);
        if let Some(trigger) = &self.view_trigger {
            window.focus(trigger);
        }
        cx.notify();
    }

    fn handles(&mut self, id: &str, cx: &mut Context<Self>) -> (FocusHandle, FocusHandle) {
        if let Some((_, a, b)) = self.card_focus.iter().find(|(i, _, _)| i == id) {
            return (a.clone(), b.clone());
        }
        let pair = (cx.focus_handle(), cx.focus_handle());
        self.card_focus
            .push((id.to_string(), pair.0.clone(), pair.1.clone()));
        pair
    }

    fn card(
        &mut self,
        row: &AgentPresetRow,
        built_in: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let code_family = cx.theme().typography.code_family.clone();
        let copy = self.copy;
        let display = preset_display_text(
            &row.id,
            row.name.as_deref(),
            row.description.as_deref(),
            &copy,
        );
        let action = selection_action(row, &copy);
        let hairline = style::section::hairline_width(window.scale_factor());
        let disabled = card_disabled(row, self.state.saving);
        let (body_focus, view_focus) = self.handles(&row.id, cx);
        let description = display
            .description
            .clone()
            .unwrap_or_else(|| copy.t("noDescription").to_string());
        let group_tag = copy.t(if row.is_default {
            "inUse"
        } else if built_in {
            "builtInGroup"
        } else {
            "customGroup"
        });
        let tag = div()
            .flex()
            .flex_none()
            .items_center()
            .px(px(8.0))
            .py(px(1.0))
            .rounded(px(radius::PILL))
            .text_size(px(11.0))
            .line_height(px(17.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .whitespace_nowrap()
            .map(|el| {
                if row.is_default {
                    el.bg(p.alias_label_primary).text_color(p.alias_bg_layer_3)
                } else {
                    el.border(px(hairline))
                        .border_color(p.alias_border_l4)
                        .text_color(p.alias_label_tertiary)
                }
            })
            .child(group_tag);
        let broken_group = SharedString::from(format!("broken-group-{}", row.id));
        let broken_badge = row.broken.is_some().then(|| {
            div()
                .id(SharedString::from(format!("broken-{}", row.id)))
                .group(broken_group.clone())
                .flex()
                .items_center()
                .px(px(8.0))
                .py(px(1.0))
                .rounded(px(radius::PILL))
                .text_size(px(11.0))
                .line_height(px(17.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .bg(p.alias_state_error_primary)
                .text_color(p.alias_bg_layer_3)
                .child(copy.t("brokenBadge"))
        });
        let keyboard_modality = InputModality::current(cx) == InputModality::Keyboard;
        let broken_tip = row.broken.clone().filter(|_| !self.coarse_pointer).map(|reason| {
            div()
                .absolute()
                .left_0()
                .top(px(27.0))
                .max_w(px(style::section::card_content_width(self.width, hairline)))
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(radius::SM))
                .bg(p.alias_label_primary)
                .text_color(p.alias_bg_layer_3)
                .text_size(px(11.0))
                .line_height(px(16.5))
                .font_weight(gpui::FontWeight::NORMAL)
                .opacity(0.0)
                .group_hover(broken_group.clone(), |style| style.opacity(1.0))
                .map(|el| {
                    if keyboard_modality {
                        el.track_focus(&body_focus)
                            .in_focus(|style| style.opacity(1.0))
                    } else {
                        el
                    }
                })
                .child(reason)
        });
        let (visible_description, truncated) = if self.coarse_pointer {
            (description.clone(), false)
        } else {
            clamp_description_text(
                &description,
                style::section::card_content_width(self.width, hairline),
                window,
            )
        };
        let desc = div()
            .id(SharedString::from(format!("desc-{}", row.id)))
            .text_size(px(style::section::DESC_FONT))
            .line_height(px(style::section::DESC_LINE))
            .text_color(p.alias_label_secondary)
            .when(!self.coarse_pointer, |el| {
                el.line_clamp(style::section::DESC_LINES)
                    .when(truncated, |el| el.tooltip(tooltip(description.clone())))
            })
            .child(visible_description);
        let id = row.id.clone();
        let broken = row.broken.is_some();
        let ring = dsh_ui_prelude::metrics::focus::RING_WIDTH;
        let body = div()
            .id(SharedString::from(format!("card-{}", row.id)))
            .track_focus(&body_focus)
            .focus_ring_inset(cx)
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(12.0))
            // The inset focus ring's transparent border takes part of the padding.
            .pt(px(style::section::CARD_PAD.0 - ring))
            .px(px(style::section::CARD_PAD.1 - ring))
            .pb(px(style::section::CARD_PAD.2 - ring))
            .rounded_t(px(radius::XL))
            .tooltip(tooltip(action))
            .when(disabled || broken, |el| el.cursor_default())
            .when(!disabled && !broken, |el| el.cursor_pointer())
            .when(!disabled, |el| {
                let make_default = self.actions.make_default.clone();
                el.on_click(move |_, window, cx| {
                    if !broken {
                        make_default(&id, window, cx);
                    }
                })
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_shrink()
                                    .text_size(px(style::section::NAME_FONT))
                                    .line_height(px(style::section::NAME_LINE))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(display.name.clone()),
                            )
                            .children(broken_badge)
                            .child(tag),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .max_w(relative(0.35))
                            .font_family(code_family.clone())
                            .text_size(px(style::section::ID_FONT))
                            .line_height(px(style::section::ID_LINE))
                            .text_color(p.alias_label_tertiary)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(row.id.clone()),
                    )
                    .children(broken_tip),
            )
            .child(desc)
            .when(self.coarse_pointer, |el| {
                el.children(row.broken.clone().map(|reason| {
                    div()
                        .text_size(px(12.0))
                        .text_color(p.alias_state_error_primary)
                        .child(reason)
                }))
            });
        let help = preset_guide(&row.id, if built_in { "system" } else { "user" });
        let help_button = |label: SharedString,
                           page: PresetGuidePage,
                           guide: PresetGuide,
                           id: String,
                           cx: &mut Context<Self>| {
            div()
                .id(SharedString::from(format!("{id}-{page:?}")))
                .flex()
                .items_center()
                .justify_center()
                .h(px(36.0))
                .px(px(6.0))
                .rounded(px(radius::MD))
                .text_size(px(12.0))
                .line_height(px(22.0))
                .text_color(p.alias_label_tertiary)
                .cursor_pointer()
                .hover(move |s| {
                    s.text_color(p.alias_label_primary)
                        .bg(p.alias_interactive_bg_hover)
                })
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let copy = this.copy;
                    let dialog = cx.new(|cx| PresetGuideDialog::new(guide, page, copy, window, cx));
                    cx.subscribe(&dialog, |this, _, _: &GuideClosed, cx| {
                        this.guide = None;
                        cx.notify();
                    })
                    .detach();
                    this.guide = Some((guide, dialog));
                    cx.notify();
                }))
        };
        let foot_help = help.map(|guide| {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .mr_auto()
                .child(help_button(
                    copy.t("modeExplanation"),
                    PresetGuidePage::Explanation,
                    guide,
                    row.id.clone(),
                    cx,
                ))
                .child(help_button(
                    copy.t("howToUse"),
                    PresetGuidePage::Usage,
                    guide,
                    row.id.clone(),
                    cx,
                ))
        });
        let view_id = row.id.clone();
        let view_button = div()
            .id(SharedString::from(format!("view-{}", row.id)))
            .track_focus(&view_focus)
            .focus_ring_inset(cx)
            .flex()
            .items_center()
            .justify_center()
            .p(px(6.0))
            .rounded(px(radius::SM))
            .text_color(p.alias_label_tertiary)
            .cursor_pointer()
            .hover(move |s| s.bg(p.alias_bg_layer_1).text_color(p.alias_label_primary))
            .tooltip(tooltip(copy.t("view")))
            .child(icon("browse-outline").size(16.0))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.view_trigger = Some(view_focus.clone());
                (this.actions.view)(&view_id, window, cx);
            }));
        let border = if row.broken.is_some() {
            p.alias_state_error_primary
        } else if row.is_default {
            p.alias_border_selected
        } else {
            style::settings_card_stroke(&p)
        };
        div()
            .id(SharedString::from(format!("preset-card-{}", row.id)))
            .flex()
            .flex_col()
            .w(px(style::section::card_width(self.width)))
            .border(px(hairline))
            .border_color(border)
            .rounded(px(radius::XL))
            .bg(if row.is_default {
                p.alias_bg_module_platform
            } else {
                style::settings_card_fill(&p)
            })
            .when(!row.is_default, |el| {
                // `.card` fades `background` over 160 ms.
                dsh_ui_prelude::hover_fade::fade_bg(
                    el,
                    format!("preset-card-fade-{}", row.id),
                    style::settings_card_fill(&p).into(),
                    p.alias_interactive_bg_hover.into(),
                    160,
                    window,
                )
            })
            .child(body)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap(px(2.0))
                    .px(px(10.0))
                    .py(px(6.0))
                    .border_t(px(hairline))
                    .border_color(p.alias_border_l2)
                    .children(foot_help)
                    .child(view_button),
            )
            .into_any_element()
    }

    fn viewer(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.state.view.as_ref()?;
        let p = cx.theme().palette;
        let code_family = cx.theme().typography.code_family.clone();
        let title = viewer_title(&self.state, &self.copy);
        let close = self.copy.t("close");
        let panel = div()
            .id("preset-viewer")
            .track_focus(&self.viewer_focus)
            .w(px(style::section::VIEWER_WIDTH))
            .max_w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .p(px(24.0))
            .rounded(px(radius::PANEL))
            .bg(p.alias_bg_layer_3)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l2))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.close_viewer(window, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(16.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(title)
                    .child(
                        div()
                            .id("viewer-close-x")
                            .cursor_pointer()
                            .rounded(px(radius::SM))
                            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                            .tooltip(tooltip(close.clone()))
                            .child(icon("close-outline").size(18.0))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_viewer(window, cx)),
                            ),
                    ),
            )
            .child(
                // Lines keep their layout, as the oracle's `white-space: pre`
                // does, and the block scrolls both ways. The column with
                // `items_start` sizes the lines to the widest one, so the
                // scroller knows how far it can scroll sideways.
                div()
                    .id("viewer-code")
                    .max_h(px(style::section::VIEWER_MAX_HEIGHT))
                    .overflow_scroll()
                    .track_scroll(&self.viewer_scroll)
                    .flex()
                    .flex_col()
                    .items_start()
                    .border(dsh_ui_prelude::components::hairline())
                    .border_color(p.alias_border_l4)
                    .rounded(px(radius::LG))
                    .bg(p.alias_bg_layer_2)
                    .child(
                        div()
                            .flex_none()
                            .p(px(12.0))
                            .font_family(code_family)
                            .text_size(px(style::section::VIEWER_FONT))
                            .line_height(px(style::section::VIEWER_FONT * 1.5))
                            .text_color(p.alias_label_secondary)
                            .whitespace_nowrap()
                            .children(
                                view.content
                                    .replace('\t', "  ")
                                    .lines()
                                    .map(|l| div().child(l.to_string()))
                                    .collect::<Vec<_>>(),
                            ),
                    ),
            )
            .child(
                div().flex().justify_end().child(
                    div()
                        .id("viewer-close")
                        .px(px(16.0))
                        .py(px(6.0))
                        .rounded(px(radius::MD))
                        .border(px(1.0))
                        .border_color(p.alias_border_l3)
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                        .child(close)
                        .on_click(cx.listener(|this, _, window, cx| this.close_viewer(window, cx))),
                ),
            );
        Some(modal_overlay(panel.into_any_element(), window, cx))
    }
}

/// The mask covers the window from its origin: an unpositioned `anchored`
/// would start it where the section sits in the scrolled Settings page, and
/// `size_full` has no definite size to fill there, so the dialog ran off the
/// window and its body could not scroll.
fn modal_overlay(panel: AnyElement, window: &Window, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let viewport = window.viewport_size();
    gpui::deferred(
        gpui::anchored().position(gpui::point(px(0.0), px(0.0))).child(
            dsh_ui_prelude::surface::surface("agent-preset-mask", dsh_ui_prelude::surface::From::Fade, div()
                .occlude()
                .w(viewport.width)
                .h(viewport.height)
                .p(px(24.0))
                .flex()
                .items_center()
                .justify_center()
                .bg(p.alias_bg_mask_1)
                .child(dsh_ui_prelude::surface::surface("agent-preset-dialog", dsh_ui_prelude::surface::From::Center, panel))),
        ),
    )
    .with_priority(2)
    .into_any_element()
}

impl Render for AgentPresetSectionView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(catalog) = cx.try_global::<dsh_ui_prelude::Catalog>() {
            self.copy = AgentPresetCopy::new(catalog.locale());
        }
        let p = cx.theme().palette;
        let has_flow = self.actions.start_creator_draft.is_some();
        let creator = creator_available(&self.state, has_flow);
        let groups = section_groups(&self.state, self.developer_tools, creator);
        let columns = style::section::columns(self.width);
        let mut sections = Vec::new();
        for (index, group) in groups.into_iter().enumerate() {
            let cards: Vec<AnyElement> = group
                .rows
                .iter()
                .map(|row| self.card(row, group.built_in, window, cx))
                .collect();
            let mut grid = div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(style::section::CARD_GAP));
            let mut cards = cards.into_iter().peekable();
            while cards.peek().is_some() {
                let mut line = div().w_full().flex().gap(px(style::section::CARD_GAP));
                for _ in 0..columns {
                    line = line.child(cards.next().unwrap_or_else(|| {
                        div()
                            .w(px(style::section::card_width(self.width)))
                            .into_any_element()
                    }));
                }
                grid = grid.child(line);
            }
            let entry = group.creator_entry.then(|| {
                let saving = self.state.saving;
                div()
                    .id("creator-draft")
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .h(px(style::section::CREATOR_HEIGHT))
                    .border(px(1.0))
                    .border_dashed()
                    .border_color(p.alias_border_l3)
                    .rounded(px(radius::LG))
                    .text_size(px(14.0))
                    .line_height(px(22.0))
                    .text_color(p.alias_label_primary)
                    .when(saving, |el| el.opacity(0.4).cursor_default())
                    .when(!saving, |el| {
                        el.cursor_pointer()
                            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(start) = this.actions.start_creator_draft.clone() {
                                    start(window, cx);
                                    (this.actions.close_settings)(window, cx);
                                }
                            }))
                    })
                    .child(icon("plus-outline").size(14.0).color(p.alias_label_primary))
                    .child(self.copy.t("creatorDraft"))
            });
            sections.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(style::section::GROUP_GAP))
                    .when(index > 0, |el| el.mt(px(style::section::GROUP_EXTRA)))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(15.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(p.alias_label_tertiary)
                            .child(self.copy.t(if group.built_in {
                                "builtInGroup"
                            } else {
                                "customGroup"
                            })),
                    )
                    .when(!group.rows.is_empty(), |el| el.child(grid))
                    .children(entry),
            );
        }
        let width_entity = cx.weak_entity();
        let width_probe = div()
            .absolute()
            .left_0()
            .right_0()
            .h(px(1.0))
            .opacity(0.0)
            .on_children_prepainted(move |bounds, window, cx| {
                let Some(bounds) = bounds.first().copied() else {
                    return;
                };
                let width_entity = width_entity.clone();
                window.defer(cx, move |_, cx| {
                    let _ = width_entity.update(cx, |this, cx| {
                        let width: f32 = bounds.size.width.into();
                        let width = width.min(style::section::MAX_WIDTH);
                        if width > 0.0 && (this.width - width).abs() > 0.01 {
                            this.width = width;
                            cx.notify();
                        }
                    });
                });
            })
            .child(div().size_full());
        div()
            .relative()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(style::section::GAP))
            .max_w(px(style::section::MAX_WIDTH))
            .text_color(p.alias_label_primary)
            .child(width_probe)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .line_height(px(24.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .child(self.copy.t("nav")),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(p.alias_label_tertiary)
                            .child(self.copy.t("sectionIntro")),
                    ),
            )
            .children(self.state.error.clone().map(|e| {
                div()
                    .text_size(px(12.0))
                    .text_color(p.alias_state_error_primary)
                    .child(e)
            }))
            .children(sections)
            .children(
                self.guide
                    .as_ref()
                    .map(|(_, dialog)| modal_overlay(dialog.clone().into_any_element(), window, cx)),
            )
            .children(self.viewer(window, cx))
    }
}

/// Emitted when the guide closes (Escape, ×); the section drops the dialog.
pub struct GuideClosed;

/// Read-only mode help with two tabs; each page keeps its own scroll position.
pub struct PresetGuideDialog {
    guide: PresetGuide,
    page: PresetGuidePage,
    copy: AgentPresetCopy,
    scroll: [ScrollHandle; 2],
    /// Close ×, explanation tab, usage tab, active panel: the Tab-trap order.
    focus: [FocusHandle; 4],
}

impl gpui::EventEmitter<GuideClosed> for PresetGuideDialog {}

impl PresetGuideDialog {
    pub fn new(
        guide: PresetGuide,
        page: PresetGuidePage,
        copy: AgentPresetCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = [
            cx.focus_handle(),
            cx.focus_handle(),
            cx.focus_handle(),
            cx.focus_handle(),
        ];
        // The selected tab takes focus on open.
        window.focus(
            &focus[if page == PresetGuidePage::Explanation {
                1
            } else {
                2
            }],
        );
        Self {
            guide,
            page,
            copy,
            scroll: [ScrollHandle::new(), ScrollHandle::new()],
            focus,
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => {
                cx.stop_propagation();
                cx.emit(GuideClosed);
            }
            "tab" => {
                let focused = self.focus.iter().position(|f| f.is_focused(window));
                if let Some(next) =
                    trap_tab(focused, self.focus.len(), event.keystroke.modifiers.shift)
                {
                    cx.stop_propagation();
                    window.focus(&self.focus[next]);
                } else if let Some(i) = focused {
                    cx.stop_propagation();
                    let next = if event.keystroke.modifiers.shift {
                        i - 1
                    } else {
                        i + 1
                    };
                    window.focus(&self.focus[next]);
                }
            }
            "left" | "right"
                if self.focus[1].is_focused(window) || self.focus[2].is_focused(window) =>
            {
                self.page = if self.page == PresetGuidePage::Explanation {
                    PresetGuidePage::Usage
                } else {
                    PresetGuidePage::Explanation
                };
                window.focus(
                    &self.focus[if self.page == PresetGuidePage::Explanation {
                        1
                    } else {
                        2
                    }],
                );
                cx.notify();
            }
            _ => {}
        }
    }

    fn markdown(&self, text: &str, cx: &App) -> AnyElement {
        let p = cx.theme().palette;
        let mut column = div().flex().flex_col();
        for block in dsh_ui_prelude::markdown::parse(text) {
            let source = text.get(block.source.clone()).unwrap_or("").trim();
            let quote = source.starts_with('>');
            let heading = source.starts_with("### ");
            let body = source
                .trim_start_matches("### ")
                .lines()
                .map(|l| l.trim_start_matches('>').trim_start())
                .collect::<Vec<_>>()
                .join("\n");
            column = column.child(if heading {
                div()
                    .mt(px(28.0))
                    .mb(px(10.0))
                    .text_size(px(16.0))
                    .line_height(px(24.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(body)
            } else if quote {
                div()
                    .my(px(10.0))
                    .px(px(16.0))
                    .py(px(14.0))
                    .rounded(px(radius::LG))
                    .bg(p.alias_bg_module_platform)
                    .text_size(px(16.0))
                    .line_height(px(26.0))
                    .child(body)
            } else {
                div()
                    .mb(px(16.0))
                    .text_size(px(16.0))
                    .line_height(px(16.0 * 1.625))
                    .child(body)
            });
        }
        column.into_any_element()
    }
}

impl Focusable for PresetGuideDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus[3].clone()
    }
}

impl Render for PresetGuideDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(catalog) = cx.try_global::<dsh_ui_prelude::Catalog>() {
            self.copy = AgentPresetCopy::new(catalog.locale());
        }
        let p = cx.theme().palette;
        let copy = self.copy;
        let tab = |label: SharedString,
                   page: PresetGuidePage,
                   focus: &FocusHandle,
                   current: PresetGuidePage,
                   cx: &mut Context<Self>| {
            let selected = page == current;
            div()
                .id(SharedString::from(format!("guide-tab-{page:?}")))
                .track_focus(focus)
                .focus_ring_inset(cx)
                .flex_1()
                .flex()
                .justify_center()
                .py(px(4.0))
                .rounded(px(radius::SM))
                .text_size(px(14.0))
                .cursor_pointer()
                .when(selected, |el| {
                    el.bg(p.alias_bg_layer_3).text_color(p.alias_label_primary)
                })
                .when(!selected, |el| el.text_color(p.alias_label_secondary))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.page = page;
                    cx.notify();
                }))
        };
        let index = if self.page == PresetGuidePage::Explanation {
            0
        } else {
            1
        };
        let panel_content =
            match self.page {
                PresetGuidePage::Explanation => self.markdown(&copy.t(self.guide.explanation), cx),
                PresetGuidePage::Usage => div()
                    .flex()
                    .flex_col()
                    .gap(px(style::guide::EXAMPLE_GAP))
                    .children(guide_examples(&copy.t(self.guide.usage)).into_iter().map(
                        |example| {
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(px(10.0))
                                        .mb(px(8.0))
                                        .child(
                                            div()
                                                .text_size(px(16.0))
                                                .line_height(px(24.0))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .child(example.title),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(4.0))
                                                .px(px(6.0))
                                                .rounded(px(radius::XS))
                                                .bg(p.alias_interactive_bg_hover)
                                                .text_size(px(12.0))
                                                .text_color(p.alias_label_secondary)
                                                .child(icon("list-pen-outline").size(12.0))
                                                .child(copy.t("guideExampleTask")),
                                        ),
                                )
                                .child(self.markdown(&example.body, cx))
                        },
                    ))
                    .into_any_element(),
            };
        let (t, r, b, l) = style::guide::HEADER_PAD;
        div()
            .id("preset-guide")
            .w(px(style::guide::WIDTH))
            .h(px(style::guide::HEIGHT))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .rounded(px(radius::PANEL))
            .bg(p.alias_bg_layer_3)
            .text_color(p.alias_label_primary)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l2))
            .on_key_down(cx.listener(Self::key_down))
            .child(
                div()
                    .flex_none()
                    .pt(px(t))
                    .pr(px(r))
                    .pb(px(b))
                    .pl(px(l))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(16.0))
                            .child(
                                div()
                                    .text_size(px(style::guide::TITLE_FONT))
                                    .line_height(px(style::guide::TITLE_LINE))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(copy.t(self.guide.name)),
                            )
                            .child(
                                div()
                                    .id("guide-close")
                                    .track_focus(&self.focus[0])
                                    .focus_ring_inset(cx)
                                    .size(px(style::guide::CLOSE))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(radius::MD))
                                    .text_color(p.alias_label_tertiary)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                                    .tooltip(tooltip(copy.t("close")))
                                    .child(icon("close-outline").size(18.0))
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(GuideClosed))),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(8.0))
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(p.alias_label_secondary)
                            .child(copy.t(self.guide.intro)),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .mx(px(style::guide::TABS_MARGIN.0))
                    .mb(px(style::guide::TABS_MARGIN.1))
                    .flex()
                    .p(px(2.0))
                    .rounded(px(radius::MD))
                    .bg(p.alias_interactive_bg_hover)
                    .child(tab(
                        copy.t("modeExplanation"),
                        PresetGuidePage::Explanation,
                        &self.focus[1].clone(),
                        self.page,
                        cx,
                    ))
                    .child(tab(
                        copy.t("howToUse"),
                        PresetGuidePage::Usage,
                        &self.focus[2].clone(),
                        self.page,
                        cx,
                    )),
            )
            .child(
                div()
                    .id(SharedString::from(format!("guide-panel-{index}")))
                    .track_focus(&self.focus[3])
                    .flex_1()
                    .min_h_0()
                    // A flex column, so the scroll area's `flex_1` takes this
                    // panel's height instead of its content's.
                    .flex()
                    .flex_col()
                    // The bar sits inside the panel, clear of its edge and
                    // above its rounded bottom corners; the content padding
                    // gives the inset back so the text keeps its place.
                    .pr(px(GUIDE_BAR_INSET_RIGHT))
                    .pb(px(GUIDE_BAR_INSET_BOTTOM))
                    .child(dsh_ui_prelude::components::scroll_area(
                        ("guide-scroll", index),
                        &self.scroll[index],
                        Elevation::L2,
                        div()
                            .pl(px(28.0))
                            .pr(px(24.0 - GUIDE_BAR_INSET_RIGHT))
                            .pb(px(24.0 - GUIDE_BAR_INSET_BOTTOM))
                            .child(panel_content),
                        cx,
                    )),
            )
    }
}

/// How far the guide panel's scroll bar stays from the panel's right edge.
const GUIDE_BAR_INSET_RIGHT: f32 = 6.0;

/// How far the guide panel's scroll bar ends above the panel's bottom edge.
const GUIDE_BAR_INSET_BOTTOM: f32 = 16.0;
