use std::{cell::Cell, rc::Rc, time::Instant};

use dsh_prelude::serde_json;
use dsh_ui_prelude::{
    ActiveTheme, Elevation, FocusRing, InputModality,
    gpui::{
        App, ClickEvent, Context, FocusHandle, Font, FontWeight, InteractiveElement, IntoElement,
        ParentElement, Render, Rgba, ScrollHandle, ShapedLine, SharedString,
        StatefulInteractiveElement, Styled, StyledText, TextRun, Window, canvas, div,
        prelude::FluentBuilder, px, relative,
    },
    icon,
    locale::Catalog,
    metrics::{motion, radius},
};

use super::locales::{SkillKey, message};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SkillState {
    Preparing,
    Running,
    Ok,
    Error,
    Stopped,
}

/// Text blocks are retained verbatim. The generic tool adapter supplies indent-2 JSON for other blocks.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResultBlock {
    Text(String),
    StructuredJson(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToolError {
    pub name: String,
    pub code: String,
}

/// The keyed ToolView payload. Settled arguments come from the paired call, never from the live catalog.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SkillCall {
    Preparing,
    Started {
        call_id: String,
        args_raw: Option<String>,
    },
    Settled {
        call_id: String,
        args_raw: Option<String>,
        is_error: bool,
        error: Option<ToolError>,
        content: Vec<ResultBlock>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RowModel {
    pub state: SkillState,
    pub name: String,
    pub output: Option<String>,
    pub error_summary: Option<String>,
}

fn first_line(text: &str) -> &str {
    text.split_once('\n').map_or(text, |(first, _)| first)
}

fn skill_name(args: &str, call_id: &str) -> String {
    if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(args) {
        if let Some(name) = parsed
            .get("name")
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
        {
            return first_line(name).into();
        }
    }
    if args.is_empty() {
        call_id.into()
    } else {
        first_line(args).into()
    }
}

impl SkillCall {
    /// Derive the replay-stable display solely from this tool slice.
    pub fn model(&self) -> RowModel {
        let (state, name, output) = match self {
            Self::Preparing => (SkillState::Preparing, String::new(), None),
            Self::Started { call_id, args_raw } => (
                SkillState::Running,
                skill_name(args_raw.as_deref().unwrap_or(""), call_id),
                None,
            ),
            Self::Settled {
                call_id,
                args_raw,
                is_error,
                error,
                content,
            } => {
                let state = if error
                    .as_ref()
                    .is_some_and(|error| error.code == "interrupted")
                {
                    SkillState::Stopped
                } else if *is_error {
                    SkillState::Error
                } else {
                    SkillState::Ok
                };
                let output = if content.is_empty() {
                    error.as_ref().map(|e| format!("{}: {}", e.name, e.code))
                } else {
                    let text = content
                        .iter()
                        .map(|part| match part {
                            ResultBlock::Text(s) | ResultBlock::StructuredJson(s) => s.as_str(),
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    (!text.is_empty()).then_some(text)
                };
                (
                    state,
                    skill_name(args_raw.as_deref().unwrap_or(""), call_id),
                    output,
                )
            }
        };
        let error_summary = (state == SkillState::Error)
            .then(|| output.as_deref().map(first_line).map(str::to_owned))
            .flatten();
        RowModel {
            state,
            name,
            output,
            error_summary,
        }
    }
}

impl RowModel {
    /// Non-visual status text to attach to the accessible row, when applicable.
    pub fn status_key(&self) -> Option<SkillKey> {
        match self.state {
            SkillState::Preparing => Some(SkillKey::Preparing),
            SkillState::Running => Some(SkillKey::Running),
            SkillState::Error => Some(SkillKey::Failed),
            _ => None,
        }
    }
}

pub type Inspect = Rc<dyn Fn(&mut Window, &mut App)>;

/// Native per-call disclosure. Keep the Entity keyed by the durable call identity.
pub struct SkillRow {
    model: RowModel,
    inspect: Option<Inspect>,
    disclosure: FocusHandle,
    inspect_focus: FocusHandle,
    scroll: ScrollHandle,
    expanded: bool,
    hovered: Hover,
    card_hovered: bool,
    inspect_hovered: bool,
    inspect_visibility: Hover,
    scrollbar_hovered: bool,
    reduced_motion: bool,
    hover_available: bool,
    shimmer_since: Option<Instant>,
    shimmer_width: Rc<Cell<f32>>,
}

struct Hover {
    start: Instant,
    from: f32,
    over: bool,
}

impl Hover {
    fn value(&self, now: Instant, reduced: bool) -> f32 {
        let to = f32::from(u8::from(self.over));
        if reduced {
            return to;
        }
        let t = now.duration_since(self.start).as_secs_f32() / motion::FAST.as_secs_f32();
        self.from + (to - self.from) * motion::cubic_bezier((0.25, 0.1, 0.25, 1.), t)
    }

    fn set(&mut self, over: bool, reduced: bool) {
        let now = Instant::now();
        self.from = self.value(now, reduced);
        self.start = now;
        self.over = over;
    }
}

fn mix(from: Rgba, to: Rgba, t: f32) -> Rgba {
    let channel = |a: f32, b: f32| a + (b - a) * t;
    Rgba {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a: channel(from.a, to.a),
    }
}

/// Composite the translucent shimmer copy over the semantic base glyph colour,
/// matching the browser's masked overlay more closely than interpolating the two
/// independent colours. All channels are straight-alpha values.
fn shimmer_over(base: Rgba, shimmer: Rgba, mask: f32) -> Rgba {
    let source_alpha = shimmer.a * mask.clamp(0.0, 1.0);
    let base_alpha = base.a * (1.0 - source_alpha);
    let alpha = source_alpha + base_alpha;
    if alpha <= f32::EPSILON {
        return Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
    }
    Rgba {
        r: (shimmer.r * source_alpha + base.r * base_alpha) / alpha,
        g: (shimmer.g * source_alpha + base.g * base_alpha) / alpha,
        b: (shimmer.b * source_alpha + base.b * base_alpha) / alpha,
        a: alpha,
    }
}

fn shimmer_strength(sweep: f32, x: f32, y: f32, width: f32, height: f32) -> f32 {
    // CSS linear-gradient(105deg): 0deg points up, positive angles rotate
    // clockwise in the web's y-down coordinate system.
    let angle = 105.0_f32.to_radians();
    let axis_x = angle.sin();
    let axis_y = -angle.cos();
    let length = width * axis_x + height * axis_y;
    if length <= f32::EPSILON {
        return 0.0;
    }
    let local_x = x - sweep * width;
    let position = (local_x * axis_x + y * axis_y) / length;
    ((0.5 - (position - 0.5).abs()) / 0.4).clamp(0.0, 1.0)
}

fn text_run(len: usize, font: &Font, color: Rgba) -> TextRun {
    TextRun {
        len,
        font: font.clone(),
        color: color.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// Shape one single-line fragment with the same family, size and weight the
/// host row uses. The probe is reused for fragment widths and per-glyph x
/// positions; color-only run differences do not change those measurements.
fn shape_fragment(text: &str, font: &Font, font_size: f32, window: &mut Window) -> ShapedLine {
    window.text_system().shape_line(
        SharedString::from(text.to_owned()),
        px(font_size),
        &[text_run(
            text.len(),
            font,
            Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
        )],
        None,
    )
}

fn glyph_centers(line: &ShapedLine) -> Vec<(usize, f32)> {
    let mut glyphs = Vec::new();
    for run in &line.runs {
        for glyph in &run.glyphs {
            glyphs.push((glyph.index, f32::from(glyph.position.x)));
        }
    }
    glyphs.sort_by(|(_, a), (_, b)| a.total_cmp(b));
    let width = f32::from(line.width);
    let mut centers = Vec::with_capacity(glyphs.len());
    for (ix, (index, x)) in glyphs.iter().enumerate() {
        let next = glyphs
            .get(ix + 1)
            .map_or(width, |(_, next_x)| (*next_x).max(*x));
        centers.push((*index, x + (next - x) / 2.0));
    }
    centers.sort_by_key(|(index, _)| *index);
    centers
}

fn center_at(centers: &[(usize, f32)], byte_index: usize) -> f32 {
    centers
        .binary_search_by_key(&byte_index, |(index, _)| *index)
        .map_or_else(
            |insertion| {
                insertion
                    .checked_sub(1)
                    .and_then(|previous| centers.get(previous))
                    .or_else(|| centers.first())
                    .map_or(0.0, |(_, center)| *center)
            },
            |exact| centers.get(exact).map_or(0.0, |(_, center)| *center),
        )
}

/// Text fragment whose glyph colours follow the same horizontal trapezoid as
/// the browser mask. Inactive text keeps one shaping run; active text splits
/// only where the sampled mask value changes, so long unaffected prefixes and
/// suffixes remain single runs.
fn shimmer_fragment(
    text: &str,
    probe: &ShapedLine,
    font: &Font,
    base: Rgba,
    shimmer: Rgba,
    x_offset: f32,
    total_width: f32,
    line_height: f32,
    sweep: Option<f32>,
) -> StyledText {
    let Some(sweep) = sweep.filter(|_| total_width > 0.0 && !text.is_empty()) else {
        return StyledText::new(text.to_owned()).with_runs(vec![text_run(text.len(), font, base)]);
    };
    let centers = glyph_centers(probe);
    let mut runs = Vec::new();
    let mut run_start = 0;
    let mut run_color = None;
    for (byte_index, _) in text.char_indices() {
        let color = shimmer_over(
            base,
            shimmer,
            shimmer_strength(
                sweep,
                x_offset + center_at(&centers, byte_index),
                line_height / 2.0,
                total_width,
                line_height,
            ),
        );
        if run_color.is_some_and(|current| current != color) {
            runs.push(text_run(byte_index - run_start, font, run_color.unwrap()));
            run_start = byte_index;
        }
        if run_color.is_none() {
            run_color = Some(color);
        } else if run_start == byte_index {
            run_color = Some(color);
        }
    }
    if let Some(color) = run_color {
        runs.push(text_run(text.len() - run_start, font, color));
    }
    StyledText::new(text.to_owned()).with_runs(runs)
}

/// Uppercase instructions label with the oracle's `letter-spacing: 0.04em`
/// at its fixed 11px size (0.44px per character boundary).
fn tracked_uppercase_label(text: &str) -> impl IntoElement {
    div().flex().flex_none().h(px(16.)).items_center().children(
        text.to_uppercase()
            .chars()
            .map(|ch| div().flex_none().mr(px(0.44)).child(ch.to_string())),
    )
}

fn shimmering(state: SkillState) -> bool {
    matches!(state, SkillState::Preparing | SkillState::Running)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum InspectKeyDown {
    Ignore,
    Activate,
    Suppress,
}

/// Native button keyboard contract: Enter clicks on key-down, Space suppresses
/// scrolling on key-down and clicks on key-up.
fn inspect_key_down(key: &str) -> InspectKeyDown {
    match key {
        "enter" => InspectKeyDown::Activate,
        "space" => InspectKeyDown::Suppress,
        _ => InspectKeyDown::Ignore,
    }
}

fn inspect_key_up_activates(key: &str) -> bool {
    key == "space"
}

/// CSS `1.5s steps(48, end) 0.3s` sweep position after the delay. The sweep
/// travels from -100% to +100% during the first two keyframe thirds, then
/// stays offscreen for the remaining third of the cycle.
fn shimmer_position(elapsed_after_delay: f32) -> f32 {
    let cycle = elapsed_after_delay.rem_euclid(1.5);
    if cycle >= 1.0 {
        1.0
    } else {
        let step = (cycle * 48.0).floor().min(47.0);
        -1.0 + step / 24.0
    }
}

impl SkillRow {
    pub fn new(call: &SkillCall, inspect: Option<Inspect>, cx: &mut Context<Self>) -> Self {
        let model = call.model();
        let now = Instant::now();
        Self {
            shimmer_since: shimmering(model.state).then_some(now),
            model,
            inspect,
            disclosure: cx.focus_handle(),
            inspect_focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            expanded: false,
            hovered: Hover {
                start: now,
                from: 0.,
                over: false,
            },
            card_hovered: false,
            inspect_hovered: false,
            inspect_visibility: Hover {
                start: now,
                from: 0.,
                over: false,
            },
            scrollbar_hovered: false,
            reduced_motion: false,
            hover_available: true,
            shimmer_width: Rc::new(Cell::new(0.0)),
        }
    }

    /// Update the durable payload without replacing a started row's disclosure state.
    pub fn update(&mut self, call: &SkillCall, inspect: Option<Inspect>, cx: &mut Context<Self>) {
        let next = call.model();
        if next.state != self.model.state {
            self.shimmer_since = shimmering(next.state).then(Instant::now);
        }
        if self.model.output.is_some() && (!self.expanded || next.output.is_none()) {
            self.scroll = ScrollHandle::new();
        }
        self.model = next;
        self.inspect = inspect;
        cx.notify();
    }

    /// Supply shell-resolved motion and pointer capabilities.
    pub fn set_environment(
        &mut self,
        reduced_motion: bool,
        hover_available: bool,
        cx: &mut Context<Self>,
    ) {
        self.reduced_motion = reduced_motion;
        self.hover_available = hover_available;
        cx.notify();
    }

    pub fn model(&self) -> &RowModel {
        &self.model
    }

    pub fn is_open(&self) -> bool {
        self.expanded && self.model.output.is_some()
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.model.output.is_some() {
            self.expanded = !self.expanded;
            if !self.expanded {
                self.scroll = ScrollHandle::new();
            }
            cx.notify();
        }
    }
}

impl Render for SkillRow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let hover = if self.hover_available {
            self.hovered.value(now, self.reduced_motion)
        } else {
            0.
        };
        let theme = cx.theme();
        let p = theme.palette;
        let ty = &theme.typography;
        let locale = cx.global::<Catalog>().locale();
        let t = |key| message(locale, key);
        let row_height = 24. + ty.delta();
        let icon_size = 14. + ty.delta();
        let open = self.is_open();
        let expandable = self.model.output.is_some();
        let preparing = self.model.state == SkillState::Preparing;
        let ink = mix(p.alias_label_tertiary, p.alias_label_secondary, hover);
        let error = p.alias_state_error_primary;
        let (summary, summary_ink) = match self.model.state {
            SkillState::Stopped => (t(SkillKey::Stopped), p.alias_state_warn_label),
            SkillState::Error => (
                self.model
                    .error_summary
                    .as_deref()
                    .unwrap_or(&self.model.name),
                error,
            ),
            _ => (&*self.model.name, ink),
        };
        let sweep = self
            .shimmer_since
            .filter(|_| !self.reduced_motion)
            .and_then(|start| {
                let elapsed = now.duration_since(start).as_secs_f32();
                window.request_animation_frame();
                (elapsed >= 0.3).then(|| shimmer_position(elapsed - 0.3))
            });
        if !self.reduced_motion
            && self.hover_available
            && now.duration_since(self.hovered.start) < motion::FAST
        {
            window.request_animation_frame();
        }
        let inspect_target = self.card_hovered
            || (self.inspect_focus.is_focused(window)
                && InputModality::current(cx) == InputModality::Keyboard);
        if self.inspect_visibility.over != inspect_target {
            self.inspect_visibility
                .set(inspect_target, self.reduced_motion);
        }
        let inspect_opacity = if self.hover_available {
            self.inspect_visibility.value(now, self.reduced_motion)
        } else {
            1.0
        };
        if !self.reduced_motion
            && self.hover_available
            && now.duration_since(self.inspect_visibility.start) < motion::FAST
        {
            window.request_animation_frame();
        }
        let row_font = dsh_ui_prelude::gpui::font(ty.text_family.clone());
        let title = t(SkillKey::Title);
        let title_probe = shape_fragment(title, &row_font, ty.secondary_size(), window);
        let summary_probe =
            (!preparing).then(|| shape_fragment(summary, &row_font, ty.secondary_size(), window));
        let title_width = f32::from(title_probe.width);
        let separator_width = if preparing { 0.0 } else { 18.0 };
        let summary_width = summary_probe
            .as_ref()
            .map_or(0.0, |probe| f32::from(probe.width));
        let natural_width = title_width + separator_width + summary_width;
        let measured_width = self.shimmer_width.get();
        let total_width = if measured_width > 0.5 {
            measured_width
        } else {
            natural_width
        };
        let separator_position = (title_width + 9.0) / total_width.max(1.0);
        let summary_offset = title_width + separator_width;
        let separator_ink = sweep.map_or(p.alias_label_caption, |position| {
            shimmer_over(
                p.alias_label_caption,
                p.alias_label_shimmer,
                shimmer_strength(
                    position,
                    separator_position * total_width,
                    row_height / 2.0,
                    total_width,
                    row_height,
                ),
            )
        });
        let width_probe = self.shimmer_width.clone();
        let mut content = div()
            .relative()
            .flex()
            .items_center()
            .min_w_0()
            .max_w_full()
            .child(
                canvas(
                    move |bounds, _, _| width_probe.set(f32::from(bounds.size.width)),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
            .child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .child(shimmer_fragment(
                        title,
                        &title_probe,
                        &row_font,
                        ink,
                        p.alias_label_shimmer,
                        0.0,
                        total_width,
                        row_height,
                        sweep,
                    )),
            );
        if !preparing {
            content = content
                .child(
                    div()
                        .flex_none()
                        .size(px(2.))
                        .rounded(px(1.))
                        .mx(px(8.))
                        .bg(separator_ink),
                )
                .child(
                    div().flex_1().min_w_0().truncate().child(shimmer_fragment(
                        summary,
                        summary_probe
                            .as_ref()
                            .expect("started rows shape their summary"),
                        &row_font,
                        summary_ink,
                        p.alias_label_shimmer,
                        summary_offset,
                        total_width,
                        row_height,
                        sweep,
                    )),
                );
        }
        let glyph = |name| icon(name).size(icon_size).color(ink);
        let mut row = div()
            .id("skill-summary")
            .relative()
            .flex()
            .items_center()
            .min_w_0()
            .h(px(row_height))
            .overflow_hidden()
            .font_family(ty.text_family.clone())
            .text_size(px(ty.secondary_size()))
            .line_height(px(row_height))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.hovered.set(*over, this.reduced_motion);
                cx.notify();
            }))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(16. + ty.delta()))
                    .mr(px(6.))
                    .child(
                        div()
                            .opacity(if open {
                                0.
                            } else if expandable {
                                1. - hover
                            } else {
                                1.
                            })
                            .child(glyph("skill-outline")),
                    )
                    .when(expandable, |slot| {
                        slot.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .opacity(if open { 1. } else { hover })
                                .child(glyph("chevron-down-outline")),
                        )
                    }),
            );
        if let Some(status) = self.model.status_key() {
            row = row.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .size(px(1.))
                    .overflow_hidden()
                    .opacity(0.)
                    .whitespace_nowrap()
                    .child(t(status)),
            );
        }
        row = row.child(content);
        if expandable {
            row = row
                .track_focus(&self.disclosure)
                .tab_index(0)
                .cursor_pointer()
                .focus_ring(cx)
                .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                    if !event.is_keyboard() {
                        this.toggle(cx);
                    }
                }))
                .on_key_down(cx.listener(
                    |this, event: &dsh_ui_prelude::gpui::KeyDownEvent, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            window.prevent_default();
                            cx.stop_propagation();
                            this.toggle(cx);
                        }
                    },
                ));
        }
        let mut card = div()
            .id("skill-card")
            .group("skill-card")
            .flex()
            .flex_col()
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.card_hovered = *over;
                cx.notify();
            }))
            .child(row);
        if let Some(output) = self.model.output.as_ref().filter(|_| open) {
            let header = div()
                .flex_none()
                .px(px(12.))
                .py(px(8.))
                .border_b(px(0.5))
                .border_color(p.alias_border_l2)
                .bg(p.alias_markdown_code_block_banner)
                .font_family(ty.text_family.clone())
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(p.alias_label_caption)
                .child(tracked_uppercase_label(t(SkillKey::Instructions)));
            let body = div()
                .pt(px(10.))
                .pb(px(12.))
                .px(px(12.))
                .font_family(ty.code_family.clone())
                .text_size(px(ty.code_font_size))
                .line_height(px(16. + ty.code_font_size - 11.))
                .text_color(if self.model.state == SkillState::Error {
                    error
                } else {
                    p.alias_label_secondary
                })
                .child(output.clone());
            let viewport = self.scroll.bounds().size.height;
            let max_offset = self.scroll.max_offset().height;
            let mut instructions_scroll =
                div().relative().flex().flex_col().flex_1().min_h_0().child(
                    div()
                        .id("instructions-scroll")
                        .flex()
                        .flex_col()
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .child(body)
                        .on_scroll_wheel(|_, window, _| window.refresh()),
                );
            if max_offset > px(0.5) && viewport > px(0.0) {
                let content_height = viewport + max_offset;
                let ratio = (viewport / content_height).clamp(0.05, 1.0);
                let progress = (-self.scroll.offset().y / max_offset).clamp(0.0, 1.0);
                let thumb_color = cx
                    .theme()
                    .scrollbar_thumb(Elevation::L1, self.scrollbar_hovered);
                instructions_scroll = instructions_scroll.child(
                    div()
                        .id("instructions-scrollbar")
                        .absolute()
                        .top(px(6.))
                        .bottom(px(6.))
                        .right_0()
                        .w(px(5.))
                        .on_hover(cx.listener(|this, over: &bool, _, cx| {
                            this.scrollbar_hovered = *over;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .absolute()
                                .left(px(2.))
                                .w(px(1.))
                                .h(relative(ratio))
                                .top(relative(progress * (1.0 - ratio)))
                                .rounded(px(radius::SM))
                                .bg(thumb_color),
                        ),
                );
            }
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .max_h(px(260.))
                    .overflow_hidden()
                    .ml(px(4.))
                    .my(px(4.))
                    .border(px(0.5))
                    .border_color(p.alias_border_l1)
                    .rounded(px(radius::LG))
                    .bg(p.alias_markdown_code_block)
                    .child(header)
                    .child(instructions_scroll),
            );
            if let Some(inspect) = self.inspect.clone() {
                let inspect_hover = self.hover_available && self.inspect_hovered;
                let inspect_bg = if inspect_hover {
                    p.alias_interactive_bg_hover_solid
                } else {
                    p.alias_bg_base
                };
                let inspect_ink = if inspect_hover {
                    p.alias_label_primary
                } else {
                    p.alias_label_secondary
                };
                let inspect_enter = inspect.clone();
                let inspect_space = inspect.clone();
                let button = div()
                    .id("inspect")
                    .track_focus(&self.inspect_focus)
                    .tab_index(0)
                    .focus_ring(cx)
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .ml(px(4.))
                    .mt(px(4.))
                    .mb(px(2.))
                    .px(px(8.))
                    .py(px(2.))
                    .border(px(0.5))
                    .border_color(p.alias_border_l4)
                    .rounded_full()
                    .bg(inspect_bg)
                    .font_family(ty.text_family.clone())
                    .text_size(px(11.))
                    .line_height(px(16.))
                    .text_color(inspect_ink)
                    .cursor_pointer()
                    .opacity(inspect_opacity)
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        this.inspect_hovered = *over;
                        cx.notify();
                    }))
                    .child(icon("inspect-outline").color(inspect_ink))
                    .child(t(SkillKey::Inspect))
                    .on_key_down(
                        move |event: &dsh_ui_prelude::gpui::KeyDownEvent, window, cx| {
                            match inspect_key_down(event.keystroke.key.as_str()) {
                                InspectKeyDown::Activate => {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                    inspect_enter(window, cx);
                                }
                                InspectKeyDown::Suppress => {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                }
                                InspectKeyDown::Ignore => {}
                            }
                        },
                    )
                    .on_key_up(
                        move |event: &dsh_ui_prelude::gpui::KeyUpEvent, window, cx| {
                            if inspect_key_up_activates(event.keystroke.key.as_str()) {
                                window.prevent_default();
                                cx.stop_propagation();
                                inspect_space(window, cx);
                            }
                        },
                    )
                    .on_click(move |event: &ClickEvent, window, cx| {
                        if !event.is_keyboard() {
                            inspect(window, cx);
                        }
                    });
                card = card.child(div().flex().items_start().child(button));
            }
        }
        card
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_recorded_args_and_keeps_complete_error_output() {
        let result = SkillCall::Settled {
            call_id: "id".into(),
            args_raw: Some(r#"{"name":"runner\nsecond"}"#.into()),
            is_error: true,
            error: None,
            content: vec![
                ResultBlock::Text("Heading\nDetails".into()),
                ResultBlock::StructuredJson("{\n  \"type\": \"image\"\n}".into()),
            ],
        }
        .model();
        assert_eq!(result.name, "runner");
        assert_eq!(result.error_summary.as_deref(), Some("Heading"));
        assert_eq!(
            result.output.as_deref(),
            Some("Heading\nDetails\n{\n  \"type\": \"image\"\n}")
        );
    }

    #[test]
    fn interruption_precedes_error_and_empty_content_uses_durable_error() {
        let result = SkillCall::Settled {
            call_id: "id".into(),
            args_raw: None,
            is_error: true,
            error: Some(ToolError {
                name: "AbortError".into(),
                code: "interrupted".into(),
            }),
            content: vec![],
        }
        .model();
        assert_eq!(result.state, SkillState::Stopped);
        assert_eq!(result.name, "id");
        assert_eq!(result.error_summary, None);
        assert_eq!(result.output.as_deref(), Some("AbortError: interrupted"));
        assert_eq!(
            SkillCall::Started {
                call_id: "id".into(),
                args_raw: Some("{\n".into())
            }
            .model()
            .name,
            "{"
        );
    }

    #[test]
    fn inspect_matches_native_button_key_activation() {
        assert_eq!(inspect_key_down("enter"), InspectKeyDown::Activate);
        assert_eq!(inspect_key_down("space"), InspectKeyDown::Suppress);
        assert_eq!(inspect_key_down("escape"), InspectKeyDown::Ignore);
        assert!(inspect_key_up_activates("space"));
        assert!(!inspect_key_up_activates("enter"));
    }

    #[test]
    fn settled_states_and_status_copy_match_the_oracle_matrix() {
        assert_eq!(
            SkillCall::Preparing.model().status_key(),
            Some(SkillKey::Preparing)
        );
        assert_eq!(
            SkillCall::Started {
                call_id: "id".into(),
                args_raw: None,
            }
            .model()
            .status_key(),
            Some(SkillKey::Running)
        );
        let failed = SkillCall::Settled {
            call_id: "id".into(),
            args_raw: None,
            is_error: true,
            error: None,
            content: vec![ResultBlock::Text("failure".into())],
        }
        .model();
        assert_eq!(failed.status_key(), Some(SkillKey::Failed));
        assert_eq!(failed.error_summary.as_deref(), Some("failure"));
        let stopped = SkillCall::Settled {
            call_id: "id".into(),
            args_raw: None,
            is_error: false,
            error: Some(ToolError {
                name: "AbortError".into(),
                code: "interrupted".into(),
            }),
            content: vec![],
        }
        .model();
        assert_eq!(stopped.state, SkillState::Stopped);
        assert_eq!(stopped.status_key(), None);
    }

    #[test]
    fn shimmer_uses_css_steps_delay_and_hold() {
        assert_eq!(shimmer_position(0.0), -1.0);
        assert_eq!(shimmer_position((1.0 / 48.0) - 0.000_001), -1.0);
        assert!((shimmer_position(1.0 / 48.0) - (-1.0 + 1.0 / 24.0)).abs() < 0.000_001);
        assert!((shimmer_position(0.999) - (-1.0 + 47.0 / 24.0)).abs() < 0.000_001);
        assert_eq!(shimmer_position(1.0), 1.0);
        assert_eq!(shimmer_position(1.499), 1.0);
        assert_eq!(shimmer_position(1.5), -1.0);
    }

    #[test]
    fn shimmer_overlay_composites_translucent_copy_over_base() {
        let base = Rgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.5,
        };
        let shimmer = Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.5,
        };
        let out = shimmer_over(base, shimmer, 1.0);
        assert!((out.a - 0.75).abs() < 0.000_001);
        assert!((out.r - 1.0 / 3.0).abs() < 0.000_001);
        assert_eq!(out.r, out.g);
        assert_eq!(out.g, out.b);
        assert_eq!(shimmer_over(base, shimmer, 0.0), base);
    }

    #[test]
    fn shimmer_mask_uses_105_degree_gradient_axis() {
        let horizontal = shimmer_strength(-1.0, 0.0, 0.0, 200.0, 24.0);
        let at_text_center = shimmer_strength(-1.0, 0.0, 12.0, 200.0, 24.0);
        assert!((horizontal - 0.077_881).abs() < 0.000_01);
        assert!((at_text_center - 0.038_940).abs() < 0.000_01);
    }
}
