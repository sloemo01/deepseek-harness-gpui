use dsh_ui_prelude::{
    ActiveTheme, FocusRing, Locale,
    composer::{ComposerInput, ComposerInputEvent, Draft},
    gpui::{
        App, Bounds, Context, Div, Element, ElementId, Entity, EntityInputHandler, EventEmitter,
        Focusable, FontWeight, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels,
        Render, ShapedLine, SharedString, Stateful, Style, Subscription, TextRun, Window, div,
        prelude::*, px, relative, size,
    },
    icon,
};

use unicode_segmentation::UnicodeSegmentation;

use super::{
    Activation, ActivationSnapshot, Command, Goal, GoalRef, Phase, Strip, Verb,
    copy::message,
    slots::{GoalBarModel, SlotSnapshot},
};

fn collapsed_nowrap_text(text: &str) -> String {
    let mut collapsed = String::with_capacity(text.len());
    let mut pending_space = false;
    for character in text.chars() {
        if character.is_whitespace() {
            pending_space = !collapsed.is_empty();
        } else {
            if pending_space {
                collapsed.push(' ');
                pending_space = false;
            }
            collapsed.push(character);
        }
    }
    collapsed
}

struct EllipsizedLine {
    line: ShapedLine,
    line_height: Pixels,
}

/// GPUI's cached text measurement can resolve a flex-basis-zero text node
/// before Taffy assigns its final width. This element owns shaping after that
/// width exists, preserving the oracle's visible ellipsis instead of a clip.
struct EllipsizedText {
    text: SharedString,
}

impl IntoElement for EllipsizedText {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for EllipsizedText {
    type RequestLayoutState = ();
    type PrepaintState = EllipsizedLine;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let line_height = text_style
            .line_height
            .to_pixels(font_size.into(), window.rem_size());
        let style = Style {
            size: size(relative(1.).into(), line_height.into()),
            min_size: size(px(0.).into(), line_height.into()),
            ..Style::default()
        };
        (window.request_layout(style, [], _cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let line_height = text_style
            .line_height
            .to_pixels(font_size.into(), window.rem_size());
        let shape = |text: SharedString, len: usize| {
            window.text_system().shape_line(
                text,
                font_size,
                &[TextRun {
                    len,
                    font: text_style.font(),
                    color: text_style.color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                }],
                None,
            )
        };
        let collapsed = SharedString::from(collapsed_nowrap_text(&self.text));
        let full = shape(collapsed.clone(), collapsed.len());
        let line = if full.width <= bounds.size.width {
            full
        } else {
            let ellipsis = "…";
            let ends: Vec<usize> = std::iter::once(0)
                .chain(
                    collapsed
                        .grapheme_indices(true)
                        .map(|(index, grapheme)| index + grapheme.len()),
                )
                .collect();
            let mut low = 0;
            let mut high = ends.len() - 1;
            while low < high {
                let middle = (low + high + 1) / 2;
                let mut candidate = String::with_capacity(ends[middle] + ellipsis.len());
                candidate.push_str(&collapsed[..ends[middle]]);
                candidate.push_str(ellipsis);
                let len = candidate.len();
                if shape(SharedString::from(candidate), len).width <= bounds.size.width {
                    low = middle;
                } else {
                    high = middle - 1;
                }
            }
            let mut truncated = String::with_capacity(ends[low] + ellipsis.len());
            truncated.push_str(&collapsed[..ends[low]]);
            truncated.push_str(ellipsis);
            let len = truncated.len();
            shape(SharedString::from(truncated), len)
        };
        EllipsizedLine { line, line_height }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        layout: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let _ = layout
            .line
            .paint(bounds.origin, layout.line_height, window, cx);
    }
}

fn ellipsized(text: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .overflow_hidden()
        .child(EllipsizedText { text: text.into() })
}

/// Geometry projected from the conversation root's composer axis. The field
/// names mirror the CSS custom properties whose arithmetic the oracle uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GoalStripGeometry {
    /// `--dsh-composer-card-max-width`.
    pub composer_card_max_width: f32,
    /// `--dsh-composer-side-clearance`.
    pub side_clearance: f32,
    /// `--dsh-composer-dock-inset`.
    pub dock_inset: f32,
}

impl GoalStripGeometry {
    /// Largest adaptive desktop axis; hosts replace this with their measured or
    /// preferred width whenever the conversation width setting changes.
    pub const fn adaptive_default() -> Self {
        Self {
            composer_card_max_width: 912.0,
            side_clearance: 16.0,
            dock_inset: 8.0,
        }
    }

    /// Resolve the main Conversation width exactly like the oracle width
    /// controls: adaptive `max(680, min(column * 0.64, 880))`, or a dragged
    /// preference clamped to `[640, max(640, column - 176)]`.
    pub fn main_content_width(column_width: f32, width_preference: Option<f32>) -> f32 {
        if let Some(preference) = width_preference.filter(|value| value.is_finite() && *value > 0.0)
        {
            let max = (column_width - 176.0).max(640.0);
            return preference.clamp(640.0, max);
        }
        (column_width * 0.64).clamp(680.0, 880.0)
    }

    /// Geometry of a main Conversation occurrence at its live measured column
    /// width and optional resolved user width preference.
    pub fn main(column_width: f32, width_preference: Option<f32>) -> Self {
        let chat = Self::main_content_width(column_width, width_preference);
        Self {
            composer_card_max_width: chat + 32.0,
            side_clearance: 16.0,
            dock_inset: 8.0,
        }
    }

    /// Geometry of an embedded Conversation occurrence at its live frame width:
    /// `chat=min(width - 32, 880)`, `card=min(width - 16, 912)`.
    pub fn embedded(frame_width: f32) -> Self {
        Self {
            composer_card_max_width: (frame_width - 16.0).min(912.0).max(0.0),
            side_clearance: 8.0,
            dock_inset: 8.0,
        }
    }

    /// Shared transcript axis. In both oracle forms the composer card cap is
    /// exactly the chat content axis plus 32px.
    pub fn chat_content_width(self) -> f32 {
        (self.composer_card_max_width - 32.0).max(0.0)
    }

    /// Horizontal margin of the dock: side clearance plus two dock insets.
    pub fn horizontal_inset(self) -> f32 {
        self.side_clearance + 2.0 * self.dock_inset
    }

    /// `calc(var(--dsh-composer-card-max-width) - 4 * var(--dsh-composer-dock-inset))`.
    pub fn bar_max_width(self) -> f32 {
        (self.composer_card_max_width - 4.0 * self.dock_inset).max(0.0)
    }

    /// `calc(100% - 2 * side-clearance - 4 * dock-inset)` at a measured parent width.
    pub fn dock_width(self, parent_width: f32) -> f32 {
        (parent_width - 2.0 * self.side_clearance - 4.0 * self.dock_inset).max(0.0)
    }
}

impl Default for GoalStripGeometry {
    fn default() -> Self {
        Self::adaptive_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditorEnterAction {
    DelegateToInput,
    InsertNewline,
    Submit,
    Pass,
}

/// Split the oracle's InlineEditor Enter policy with the shared input's own
/// handling. Plain Shift+Enter already reaches the shared input's newline arm;
/// modified Shift+Enter is one of its pass-through combinations, so the strip
/// supplies the textarea-default newline itself.
fn editor_enter_action(
    shift: bool,
    control: bool,
    platform: bool,
    alt: bool,
    composing: bool,
) -> EditorEnterAction {
    if composing {
        EditorEnterAction::Pass
    } else if shift {
        if control || platform || alt {
            EditorEnterAction::InsertNewline
        } else {
            EditorEnterAction::DelegateToInput
        }
    } else {
        EditorEnterAction::Submit
    }
}

struct Tooltip(SharedString);

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .px(px(8.))
            .py(px(4.))
            .rounded_md()
            .max_w(px(360.))
            .bg(p.alias_tooltip_bg)
            .text_color(p.alias_tooltip_label)
            .text_size(px(12.))
            .child(self.0.clone())
    }
}

#[derive(Clone, Copy)]
enum Gesture {
    Edit,
    Save,
    Cancel,
    Clear,
    Toggle,
}

/// Native GPUI GoalBar. Commands are emitted to the Session owner, which owns
/// the Remote call and later settles the exact command back into this entity.
pub struct GoalStrip {
    strip: Strip,
    goal: Option<Goal>,
    activation: ActivationSnapshot,
    locale: Locale,
    geometry: GoalStripGeometry,
    editor: Option<(Entity<ComposerInput>, Subscription)>,
}

impl EventEmitter<Command> for GoalStrip {}

impl GoalStrip {
    pub fn new(locale: Locale) -> Self {
        Self {
            strip: Strip::new(),
            goal: None,
            activation: ActivationSnapshot::default(),
            locale,
            geometry: GoalStripGeometry::default(),
            editor: None,
        }
    }

    pub fn project(
        &mut self,
        goal: Option<Goal>,
        activation: ActivationSnapshot,
        locale: Locale,
        cx: &mut Context<Self>,
    ) {
        self.strip.sync(goal.as_ref());
        if self.strip.draft.is_none() {
            self.editor = None;
        }
        self.goal = goal;
        self.activation = activation;
        self.locale = locale;
        cx.notify();
    }

    /// Consume the exact GoalDock model: loading and absent goals both render
    /// no strip, while a ready goal carries activation already matched to its
    /// id and revision by the slot adapter.
    pub fn project_model(&mut self, model: GoalBarModel, locale: Locale, cx: &mut Context<Self>) {
        let (goal, activation) = match model.goal {
            SlotSnapshot::Loading | SlotSnapshot::Empty => (None, ActivationSnapshot::default()),
            SlotSnapshot::Ready(goal) => {
                let activation = match model.activation {
                    Some(activation) => ActivationSnapshot {
                        id: Some(goal.id.clone()),
                        revision: Some(goal.revision),
                        activation: Some(activation),
                    },
                    None => ActivationSnapshot::default(),
                };
                (Some(goal), activation)
            }
        };
        self.project(goal, activation, locale, cx);
    }

    /// Update the live composer axis. Width settings and embedded/main layout
    /// changes alter the rendered strip through this value rather than a constant.
    pub fn set_geometry(&mut self, geometry: GoalStripGeometry, cx: &mut Context<Self>) {
        if self.geometry != geometry {
            self.geometry = geometry;
            cx.notify();
        }
    }

    pub fn settle(
        &mut self,
        command: Command,
        outcome: Result<(), String>,
        cx: &mut Context<Self>,
    ) {
        self.strip.settle(command, outcome);
        if self.strip.draft.is_none() {
            self.editor = None;
        }
        cx.notify();
    }

    fn goal_reference(goal: &Goal) -> GoalRef {
        GoalRef {
            id: goal.id.clone(),
            revision: goal.revision,
        }
    }

    fn activation_for(&self, goal: &Goal) -> Option<Activation> {
        self.activation.activation_for(&Self::goal_reference(goal))
    }

    fn perform(&mut self, gesture: Gesture, window: &mut Window, cx: &mut Context<Self>) {
        let Some(goal) = self.goal.as_ref() else {
            return;
        };
        if self.strip.pending() && !matches!(gesture, Gesture::Cancel) {
            return;
        }
        let command =
            match gesture {
                Gesture::Edit => {
                    if self.strip.begin_edit(goal) {
                        let draft = Draft::new(&goal.objective);
                        let _objective_aria = message(self.locale, "objective.aria");
                        let input = cx.new(|cx| ComposerInput::new(draft, "", cx));
                        let sub =
                            cx.subscribe_in(&input, window, |this, input, event, window, cx| {
                                match event {
                                    ComposerInputEvent::DraftChanged => {
                                        this.strip.draft =
                                            Some(input.read(cx).draft().text().to_owned());
                                        cx.notify();
                                    }
                                    ComposerInputEvent::Submit { modified: _ } => {
                                        this.perform(Gesture::Save, window, cx)
                                    }
                                    ComposerInputEvent::PasteImages(_) => {}
                                    ComposerInputEvent::CommandKey(_)
                                    | ComposerInputEvent::Escape(_) => {}
                                }
                            });
                        window.focus(&input.read(cx).focus_handle(cx));
                        self.editor = Some((input, sub));
                    }
                    None
                }
                Gesture::Save => self.strip.submit_edit(goal),
                Gesture::Cancel => {
                    self.strip.cancel_edit();
                    self.editor = None;
                    None
                }
                Gesture::Clear => self.strip.begin(goal, Verb::Clear),
                Gesture::Toggle => Strip::toggle(goal, self.activation_for(goal))
                    .and_then(|verb| self.strip.begin(goal, verb)),
            };
        if let Some(command) = command {
            cx.emit(command);
        }
        cx.notify();
    }

    fn button(
        &self,
        key: &'static str,
        glyph: &'static str,
        gesture: Gesture,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = cx.theme().palette;
        let label = message(self.locale, key);
        let button = div()
            .id(key)
            .size(px(28.))
            .rounded_full()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .text_color(p.alias_label_tertiary)
            .child(icon(glyph).size(14.));
        if disabled {
            return button.opacity(0.4);
        }
        button
            .tooltip(move |_, cx: &mut App| cx.new(|_| Tooltip(label.into())).into())
            .focusable()
            .tab_index(0)
            .focus_ring_inset(cx)
            .cursor_pointer()
            .hover(move |style| {
                style
                    .bg(p.alias_interactive_bg_hover)
                    .text_color(p.alias_label_secondary)
            })
            .on_click(cx.listener(move |this, _, window, cx| this.perform(gesture, window, cx)))
            .on_key_down(cx.listener(
                move |this, event: &dsh_ui_prelude::gpui::KeyDownEvent, window, cx| {
                    if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        this.perform(gesture, window, cx);
                        cx.stop_propagation();
                    }
                },
            ))
    }
}

impl Render for GoalStrip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(goal) = self.goal.as_ref().filter(|goal| self.strip.visible(goal)) else {
            return div();
        };
        let theme = cx.theme();
        let p = theme.palette;
        let pending = self.strip.pending();
        let bar = div()
            .id("goal-strip")
            .flex()
            .w_full()
            .min_h(px(36.))
            .gap(px(10.))
            .pl(px(12.))
            .pr(px(5.))
            .py(px(4.))
            .rounded(px(12.))
            .bg(p.specific_menu)
            .shadow(theme.elevation_panel(p.alias_border_l1));
        let actions = div().flex().items_center().gap(px(8.)).flex_none();
        let error = self.strip.error.clone().map(|error| {
            ellipsized(error)
                .flex_1()
                .min_w_0()
                .text_size(px(12.))
                .line_height(px(20.))
                .text_color(p.alias_state_error_primary)
        });
        if let Some((input, _)) = &self.editor {
            let editor_focused = input.read(cx).focus_handle(cx).is_focused(window);
            let empty = self
                .strip
                .draft
                .as_deref()
                .is_none_or(|draft| draft.trim().is_empty());
            return div()
                .w_full()
                .px(px(self.geometry.horizontal_inset()))
                .flex()
                .justify_center()
                .child(
                    bar.max_w(px(self.geometry.bar_max_width()))
                        .items_end()
                        .on_key_down(cx.listener(
                            |this, event: &dsh_ui_prelude::gpui::KeyDownEvent, window, cx| {
                                let key = event.keystroke.key.as_str();
                                let modifiers = event.keystroke.modifiers;
                                if key == "escape" {
                                    this.perform(Gesture::Cancel, window, cx);
                                    cx.stop_propagation();
                                    return;
                                }
                                if key != "enter" {
                                    return;
                                }
                                let Some(input) =
                                    this.editor.as_ref().map(|(input, _)| input.clone())
                                else {
                                    return;
                                };
                                match editor_enter_action(
                                    modifiers.shift,
                                    modifiers.control,
                                    modifiers.platform,
                                    modifiers.alt,
                                    input.read(cx).draft().composition_guard(),
                                ) {
                                    EditorEnterAction::Pass
                                    | EditorEnterAction::DelegateToInput => {}
                                    EditorEnterAction::InsertNewline => {
                                        input.update(cx, |input, input_cx| {
                                            let selection = input
                                                .draft()
                                                .range_to_utf16(input.draft().selection());
                                            input.replace_text_in_range(
                                                Some(selection),
                                                "\n",
                                                window,
                                                input_cx,
                                            );
                                        });
                                        cx.stop_propagation();
                                    }
                                    EditorEnterAction::Submit => {
                                        this.perform(Gesture::Save, window, cx);
                                        cx.stop_propagation();
                                    }
                                }
                            },
                        ))
                        .child(
                            div()
                                .id("goal-editor-scroll")
                                .min_w_0()
                                .flex_1()
                                .min_h(px(28.))
                                .max_h(px(127.))
                                .overflow_y_scroll()
                                .px(px(8.))
                                .py(px(3.))
                                .border(px(0.5))
                                .border_color(if editor_focused {
                                    p.alias_state_business_primary
                                } else {
                                    p.alias_border_l4
                                })
                                .rounded(px(8.))
                                .bg(p.alias_bg_base)
                                .text_color(p.alias_label_primary)
                                .child(input.clone()),
                        )
                        .children(error)
                        .child(
                            actions
                                .child(self.button(
                                    "action.save",
                                    "check-outline",
                                    Gesture::Save,
                                    pending || empty,
                                    cx,
                                ))
                                .child(self.button(
                                    "action.cancel",
                                    "close-outline",
                                    Gesture::Cancel,
                                    pending,
                                    cx,
                                )),
                        ),
                );
        }
        let activation = self.activation_for(goal);
        let label = match (goal.phase, activation) {
            (Phase::Active, Some(Activation::Disarmed)) => "phase.active.disarmed",
            (Phase::Active, _) => "phase.active",
            (Phase::Paused, _) => "phase.paused",
            (Phase::Blocked, _) => "phase.blocked",
            (Phase::Complete, _) => return div(),
        };
        let toggle = Strip::toggle(goal, activation);
        let (key, glyph) = if toggle == Some(Verb::Resume) {
            ("action.resume", "play-outline")
        } else {
            ("action.pause", "pause-outline")
        };
        let bar = if let Some(reason) = goal
            .blocked_reason
            .clone()
            .filter(|_| goal.phase == Phase::Blocked)
        {
            let reason: SharedString = reason.message.into();
            bar.tooltip(move |_, cx| cx.new(|_| Tooltip(reason.clone())).into())
        } else {
            bar
        };
        div()
            .w_full()
            .px(px(self.geometry.horizontal_inset()))
            .flex()
            .justify_center()
            .child(
                bar.max_w(px(self.geometry.bar_max_width()))
                    .h(px(36.))
                    .items_center()
                    .child(
                        div()
                            .flex_none()
                            .text_color(p.alias_label_tertiary)
                            .child(icon("goal-outline").size(14.)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(13.))
                            .line_height(px(24.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.alias_label_primary)
                            .child(message(self.locale, label)),
                    )
                    .child(
                        ellipsized(goal.objective.clone())
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .text_color(p.alias_label_primary_dimmed),
                    )
                    .children(error)
                    .child(
                        actions
                            .child(self.button(
                                "action.edit",
                                "edit-outline",
                                Gesture::Edit,
                                pending,
                                cx,
                            ))
                            .child(self.button(
                                "action.clear",
                                "trash-outline",
                                Gesture::Clear,
                                pending,
                                cx,
                            ))
                            .child(self.button(
                                key,
                                glyph,
                                Gesture::Toggle,
                                pending || toggle.is_none(),
                                cx,
                            )),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{EditorEnterAction, GoalStripGeometry, collapsed_nowrap_text, editor_enter_action};

    #[test]
    fn collapsed_nowrap_text_matches_css_white_space_collapsing() {
        assert_eq!(collapsed_nowrap_text("  alpha\n \t beta  "), "alpha beta");
        assert_eq!(collapsed_nowrap_text("alpha beta"), "alpha beta");
        assert_eq!(collapsed_nowrap_text(" \n\t "), "");
    }

    #[test]
    fn enter_policy_preserves_inline_editor_modifier_behavior() {
        assert_eq!(
            editor_enter_action(false, false, false, false, false),
            EditorEnterAction::Submit
        );
        assert_eq!(
            editor_enter_action(false, true, false, false, false),
            EditorEnterAction::Submit
        );
        assert_eq!(
            editor_enter_action(false, false, true, false, false),
            EditorEnterAction::Submit
        );
        assert_eq!(
            editor_enter_action(true, false, false, false, false),
            EditorEnterAction::DelegateToInput
        );
        assert_eq!(
            editor_enter_action(true, true, false, false, false),
            EditorEnterAction::InsertNewline
        );
        assert_eq!(
            editor_enter_action(true, false, true, false, false),
            EditorEnterAction::InsertNewline
        );
        assert_eq!(
            editor_enter_action(false, false, false, false, true),
            EditorEnterAction::Pass
        );
    }

    #[test]
    fn geometry_preserves_the_oracle_composer_dock_arithmetic() {
        let desktop = GoalStripGeometry::adaptive_default();
        assert_eq!(desktop.horizontal_inset(), 32.0);
        assert_eq!(desktop.bar_max_width(), 880.0);
        assert_eq!(desktop.dock_width(1_000.0), 936.0);

        let embedded = GoalStripGeometry {
            composer_card_max_width: 484.0,
            side_clearance: 8.0,
            dock_inset: 8.0,
        };
        assert_eq!(embedded.horizontal_inset(), 24.0);
        assert_eq!(embedded.bar_max_width(), 452.0);
        assert_eq!(embedded.dock_width(500.0), 452.0);
    }

    #[test]
    fn geometry_solvers_follow_main_user_width_and_embedded_oracle_axes() {
        // Live oracle measurement at a 1160px conversation column: the adaptive
        // 64% axis is 742.4px, so the composer cap is 774.4px.
        let main = GoalStripGeometry::main(1_160.0, None);
        assert!((main.chat_content_width() - 742.4).abs() < 0.001);
        assert!((main.composer_card_max_width - 774.4).abs() < 0.001);
        assert_eq!(main.side_clearance, 16.0);
        assert_eq!(main.dock_inset, 8.0);

        assert_eq!(GoalStripGeometry::main_content_width(1_000.0, None), 680.0);
        assert_eq!(GoalStripGeometry::main_content_width(2_000.0, None), 880.0);

        // Live oracle at a 1280px viewport: column 1000px, resolved chat
        // 680px, card calc(680px + 32px), dock parent 993px.
        let live = GoalStripGeometry::main(1_000.0, None);
        assert_eq!(live.composer_card_max_width, 712.0);
        assert_eq!(live.bar_max_width(), 680.0);
        assert_eq!(live.dock_width(993.0), 929.0);
        assert_eq!(
            GoalStripGeometry::main_content_width(1_000.0, Some(500.0)),
            640.0
        );
        assert_eq!(
            GoalStripGeometry::main_content_width(1_000.0, Some(900.0)),
            824.0
        );

        let embedded = GoalStripGeometry::embedded(500.0);
        assert_eq!(embedded.composer_card_max_width, 484.0);
        assert_eq!(embedded.chat_content_width(), 452.0);
        assert_eq!(embedded.side_clearance, 8.0);
        let capped = GoalStripGeometry::embedded(1_000.0);
        assert_eq!(capped.composer_card_max_width, 912.0);
        assert_eq!(capped.chat_content_width(), 880.0);
    }
}
