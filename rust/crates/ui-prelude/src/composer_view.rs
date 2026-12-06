use std::ops::Range;

use gpui::prelude::*;
use gpui::{
    App, AvailableSpace, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, Hsla, InspectorElementId, IntoElement, KeyDownEvent, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, ScrollHandle,
    SharedString, Style, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, WrappedLine,
    div, fill, point, px, relative, size,
};

use super::{Draft, EnterAction, EnterGesture, Motion};
use crate::{
    caret::{Caret, paint_caret, selection_color},
    theme::Theme,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposerInputEvent {
    DraftChanged,
    Submit { modified: bool },
}

type DraftGate = Box<dyn FnMut(&Draft) -> bool>;
type PasteHook = Box<dyn FnMut(&mut Window, &mut App) -> bool>;

/// Focusable plain-text input. The owner decides if submission is available,
/// handles submit events, and decides when to clear or replace the draft.
pub struct ComposerInput {
    draft: Draft,
    focus: FocusHandle,
    placeholder: SharedString,
    layout: Option<DraftLayout>,
    /// While the mouse selects: the text the press selected, and its click count.
    mouse_selecting: Option<(Range<usize>, usize)>,
    caret: Caret,
    accent_caret: bool,
    inherit_text_size: bool,
    secret: bool,
    placeholder_color: fn(&crate::theme::Palette) -> gpui::Rgba,
    preferred_x: Option<Pixels>,
    can_submit: DraftGate,
    claim_enter: DraftGate,
    /// Runs before a text paste; true means it took the clipboard's contents.
    paste: Option<PasteHook>,
    decoration: Decoration,
    /// The scroller around the input, and the caret and draft length it last
    /// moved for.
    scroller: Option<(ScrollHandle, (usize, usize))>,
}

/// Owner-supplied styling that is not part of the draft text: a leading
/// accented token (a claimed command) and inline ghost text after the draft.
#[derive(Clone, Default, PartialEq)]
pub struct Decoration {
    /// Byte length of the leading token and its color.
    pub accent: Option<(usize, Hsla)>,
    /// Text painted after the draft; it is never selectable or editable.
    pub ghost: Option<(SharedString, Hsla)>,
}

impl ComposerInput {
    pub fn new(draft: Draft, placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            draft,
            focus: cx.focus_handle(),
            placeholder: placeholder.into(),
            layout: None,
            mouse_selecting: None,
            caret: Caret::default(),
            accent_caret: false,
            inherit_text_size: false,
            secret: false,
            placeholder_color: |palette| palette.alias_label_caption,
            preferred_x: None,
            can_submit: Box::new(|draft| !draft.text().trim().is_empty()),
            claim_enter: Box::new(|_| false),
            paste: None,
            decoration: Decoration::default(),
            scroller: None,
        }
    }

    /// Take the text size and line height of the surrounding element instead of
    /// the composer's.
    pub fn inherit_text_size(&mut self) {
        self.inherit_text_size = true;
    }

    /// Hide the draft behind same-byte-width mask characters and disable copying it.
    /// The byte-for-byte replacement keeps the shaped text's indexes aligned with the draft.
    pub fn set_secret(&mut self, secret: bool) {
        self.secret = secret;
    }

    /// Draw the placeholder in a palette color other than the caption color.
    pub fn placeholder_color(&mut self, color: fn(&crate::theme::Palette) -> gpui::Rgba) {
        self.placeholder_color = color;
    }

    /// Draw the caret in the theme's blue instead of the text color.
    pub fn use_accent_caret(&mut self) {
        self.accent_caret = true;
    }

    /// Keep the caret in view of the scroller around this input as it moves.
    pub fn follow_caret(&mut self, scroller: ScrollHandle) {
        self.scroller = Some((scroller, (0, 0)));
    }

    fn scroll_to_caret(&mut self, layout: &DraftLayout, window: &Window) {
        let state = (self.draft.caret(), self.draft.text().len());
        let Some((scroller, seen)) = &mut self.scroller else {
            return;
        };
        if std::mem::replace(seen, state) == state {
            return;
        }
        let Some(caret) = layout.position(state.0) else {
            return;
        };
        let view = scroller.bounds();
        let above = view.top() - caret.y;
        let below = caret.y + layout.line_height - view.bottom();
        let mut offset = scroller.offset();
        if above > px(0.) {
            offset.y = (offset.y + above).min(px(0.));
        } else if below > px(0.) {
            offset.y -= below;
        } else {
            return;
        }
        scroller.set_offset(offset);
        window.request_animation_frame();
    }

    pub fn draft(&self) -> &Draft {
        &self.draft
    }

    pub fn set_draft(&mut self, draft: Draft, cx: &mut Context<Self>) {
        self.draft = draft;
        self.edited(true, cx);
    }

    /// Insert `text` at the caret, replacing the selection.
    pub fn insert_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let changed = self.draft.insert(text);
        self.edited(changed, cx);
    }

    pub fn set_placeholder(
        &mut self,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let placeholder = placeholder.into();
        if self.placeholder != placeholder {
            self.placeholder = placeholder;
            cx.notify();
        }
    }

    /// Replace the accent/ghost decoration; the draft text is unchanged.
    pub fn set_decoration(&mut self, decoration: Decoration, cx: &mut Context<Self>) {
        if self.decoration != decoration {
            self.decoration = decoration;
            self.layout = None;
            cx.notify();
        }
    }

    pub fn set_can_submit(&mut self, gate: impl FnMut(&Draft) -> bool + 'static) {
        self.can_submit = Box::new(gate);
    }

    /// Return true after handling Enter in an open completion or command menu.
    pub fn set_enter_arbitration(&mut self, claim: impl FnMut(&Draft) -> bool + 'static) {
        self.claim_enter = Box::new(claim);
    }

    /// Offer each paste to `hook` first, such as files or an image on the
    /// clipboard; the text is pasted only when it returns false.
    pub fn set_paste_hook(&mut self, hook: impl FnMut(&mut Window, &mut App) -> bool + 'static) {
        self.paste = Some(Box::new(hook));
    }

    fn edited(&mut self, changed: bool, cx: &mut Context<Self>) {
        self.preferred_x = None;
        if changed {
            self.layout = None;
            cx.emit(ComposerInputEvent::DraftChanged);
        }
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if key == "enter" {
            let mut gesture = EnterGesture {
                shift: mods.shift,
                control: mods.control,
                command: mods.platform,
                alt: mods.alt,
                composing: self.draft.composition_guard(),
                repeat: event.is_held,
                ..EnterGesture::default()
            };
            if gesture.resolve() == EnterAction::Consume {
                gesture.claimed_by_overlay = (self.claim_enter)(&self.draft);
                if !gesture.claimed_by_overlay && !gesture.repeat {
                    gesture.can_submit = (self.can_submit)(&self.draft);
                }
            }
            match gesture.resolve() {
                EnterAction::Pass => return,
                EnterAction::Consume => {}
                EnterAction::Newline => {
                    let changed = self.draft.insert("\n");
                    self.edited(changed, cx);
                }
                EnterAction::Submit { modified } => {
                    cx.emit(ComposerInputEvent::Submit { modified })
                }
            }
        } else {
            if self.draft.is_composing() {
                return;
            }
            let mac = gpui::is_macos();
            let shortcut = if mac {
                mods.platform && !mods.control
            } else {
                mods.control && !mods.platform
            };
            let word = if mac {
                mods.alt && !mods.control && !mods.platform
            } else {
                shortcut && !mods.alt
            };
            let plain = !mods.alt && !mods.control && !mods.platform;
            let horizontal = |left| match (left, word, mac && shortcut) {
                (true, true, _) => Motion::WordLeft,
                (false, true, _) => Motion::WordRight,
                (true, _, true) => Motion::LineStart,
                (false, _, true) => Motion::LineEnd,
                (true, _, _) => Motion::Left,
                (false, _, _) => Motion::Right,
            };
            let mut changed = false;
            let vertical = match key {
                "up" | "down" if plain => {
                    let Some(layout) = &self.layout else { return };
                    let Some(mut caret) = layout.position(self.draft.caret()) else {
                        return;
                    };
                    caret.x = *self.preferred_x.get_or_insert(caret.x);
                    caret.y += if key == "up" {
                        -layout.line_height
                    } else {
                        layout.line_height
                    };
                    self.draft.select_to(layout.index(caret), mods.shift);
                    cx.notify();
                    true
                }
                "left" | "right" if plain || word || (mac && shortcut && !mods.alt) => {
                    self.draft.move_caret(horizontal(key == "left"), mods.shift);
                    false
                }
                "home" | "end" if plain || (shortcut && !mods.alt) => {
                    let motion = match (key, shortcut) {
                        ("home", true) => Motion::DocumentStart,
                        ("home", false) => Motion::LineStart,
                        (_, true) => Motion::DocumentEnd,
                        _ => Motion::LineEnd,
                    };
                    self.draft.move_caret(motion, mods.shift);
                    false
                }
                "backspace" | "delete" if plain || word => {
                    changed = self.draft.delete(horizontal(key == "backspace"));
                    false
                }
                "a" if shortcut && !mods.alt && !mods.shift => {
                    self.draft.select_all();
                    false
                }
                "z" if shortcut && !mods.alt => {
                    changed = if mods.shift {
                        self.draft.redo()
                    } else {
                        self.draft.undo()
                    };
                    false
                }
                "y" if !mac && shortcut && !mods.alt && !mods.shift => {
                    changed = self.draft.redo();
                    false
                }
                "c" | "x" if shortcut && !mods.alt && !mods.shift => {
                    let selection = self.draft.selection();
                    if !selection.is_empty() && !self.secret {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            self.draft.text()[selection].to_owned(),
                        ));
                        if key == "x" {
                            changed = self.draft.delete(Motion::Left);
                        }
                    }
                    false
                }
                "v" if shortcut && !mods.alt && !mods.shift => {
                    if self.paste.as_mut().is_some_and(|hook| hook(window, cx)) {
                        // The hook took the clipboard's contents.
                    } else if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
                    {
                        changed = self.draft.insert(&text);
                    }
                    false
                }
                _ => return,
            };
            if !vertical {
                self.edited(changed, cx);
            }
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    /// Handle a press on the input or on padding around it: one click places
    /// the caret, two select a word and three a line. Dragging extends the
    /// selection by the same unit.
    pub fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus.focus(window);
        self.caret.restart();
        let Some(layout) = &self.layout else { return };
        let offset = layout.index(event.position);
        if event.modifiers.shift {
            self.draft.select_to(offset, true);
            let selection = self.draft.selection();
            let anchor = if self.draft.selection_reversed() {
                selection.end
            } else {
                selection.start
            };
            self.mouse_selecting = Some((anchor..anchor, 1));
        } else {
            let unit = self.unit_at(offset, event.click_count);
            self.draft.select_to(unit.start, false);
            self.draft.select_to(unit.end, true);
            self.mouse_selecting = Some((unit, event.click_count));
        }
        self.edited(false, cx);
    }

    fn unit_at(&self, offset: usize, clicks: usize) -> Range<usize> {
        match clicks {
            0 | 1 => offset..offset,
            2 => self.draft.word_at(offset),
            _ => self.draft.line_at(offset),
        }
    }

    fn mouse_drag(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((pressed, clicks)) = self.mouse_selecting.clone() else {
            return;
        };
        let Some(layout) = &self.layout else { return };
        let unit = self.unit_at(layout.index(position), clicks);
        if unit.start < pressed.start {
            self.draft.select_to(pressed.end, false);
            self.draft.select_to(unit.start, true);
        } else {
            self.draft.select_to(pressed.start, false);
            self.draft.select_to(unit.end.max(pressed.end), true);
        }
        self.edited(false, cx);
    }
}

impl EventEmitter<ComposerInputEvent> for ComposerInput {}

impl Focusable for ComposerInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ComposerInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut input = div()
            .w_full()
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .child(DraftElement(cx.entity()));
        if !self.inherit_text_size
            && let Some(theme) = cx.try_global::<Theme>()
        {
            let text = theme.typography.composer();
            input = input
                .text_size(px(text.size))
                .line_height(px(text.line_height));
        }
        input
    }
}

impl EntityInputHandler for ComposerInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.draft.range_from_utf16(range);
        *adjusted = Some(self.draft.range_to_utf16(range.clone()));
        Some(self.draft.text()[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.draft.range_to_utf16(self.draft.selection()),
            reversed: self.draft.selection_reversed(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.draft
            .marked()
            .map(|range| self.draft.range_to_utf16(range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.draft.finish_composition();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let changed = self.draft.commit_text(range, text);
        self.edited(changed, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let changed = self.draft.mark_text(range, text, selection);
        self.edited(changed, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.layout.as_ref()?;
        let range = self.draft.range_from_utf16(range);
        let start = layout.position(range.start)?;
        let end = layout.position(range.end)?;
        let right = if start.y == end.y {
            start.x.max(end.x) + px(1.)
        } else {
            layout.bounds.right()
        };
        Some(Bounds::from_corners(
            point(start.x.min(right), start.y),
            point(right, start.y + layout.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let layout = self.layout.as_ref()?;
        layout.bounds.localize(&position)?;
        Some(self.draft.utf16_offset(layout.index(position)))
    }
}

struct DraftLayout {
    bounds: Bounds<Pixels>,
    line_height: Pixels,
    rows: Vec<WrappedLine>,
    empty: bool,
    /// Draft byte length; ghost text after it never takes the caret.
    text_len: usize,
}

impl DraftLayout {
    fn position(&self, index: usize) -> Option<Point<Pixels>> {
        if self.empty {
            return Some(self.bounds.origin);
        }
        // A caret where a line wraps belongs to the row it wraps onto.
        self.visual_rows()
            .take_while(|row| row.range.start <= index)
            .last()
            .filter(|row| index <= row.range.end)
            .map(|row| point(row.x(index), row.top))
    }

    fn visual_rows(&self) -> impl Iterator<Item = VisualRow<'_>> {
        let mut top = self.bounds.top();
        let mut offset = 0;
        self.rows.iter().flat_map(move |line| {
            let first = offset;
            offset += line.len() + 1;
            let mut ends: Vec<_> = line
                .wrap_boundaries()
                .iter()
                .map(|wrap| line.unwrapped_layout.runs[wrap.run_ix].glyphs[wrap.glyph_ix].index)
                .collect();
            ends.push(line.len());
            let last = ends.len() - 1;
            let mut start = 0;
            ends.into_iter()
                .enumerate()
                .map(|(i, end)| {
                    let row = VisualRow {
                        line,
                        offset: first,
                        range: first + start..first + end,
                        left: self.bounds.left(),
                        top,
                        ends_line: i == last,
                    };
                    top += self.line_height;
                    start = end;
                    row
                })
                .collect::<Vec<_>>()
        })
    }

    fn index(&self, mut position: Point<Pixels>) -> usize {
        if self.empty || position.y < self.bounds.top() {
            return 0;
        }
        position = position - self.bounds.origin;
        let mut offset = 0;
        for line in &self.rows {
            let height = line.size(self.line_height).height;
            if position.y < height {
                let mut index = line
                    .closest_index_for_position(position, self.line_height)
                    .unwrap_or_else(|index| index);
                // Past the end of a wrapped row the caret stays on that row,
                // before the space the line wrapped at.
                let row = (position.y / self.line_height) as usize;
                if let Some(wrap) = line.wrap_boundaries().get(row)
                    && index == line.unwrapped_layout.runs[wrap.run_ix].glyphs[wrap.glyph_ix].index
                    && line.text[..index].ends_with(' ')
                {
                    index -= 1;
                }
                return (offset + index).min(self.text_len);
            }
            position.y -= height;
            offset += line.len() + 1;
        }
        offset.saturating_sub(1).min(self.text_len)
    }

    fn paint_selection(&self, range: Range<usize>, color: Hsla, window: &mut Window) {
        for row in self.visual_rows() {
            if range.end <= row.range.start || range.start > row.range.end {
                continue;
            }
            let left = row.x(range.start.max(row.range.start));
            let mut right = row.x(range.end.min(row.range.end));
            // A selected line break shows as a space after the text.
            if row.ends_line && range.end > row.range.end {
                right += px(LINE_BREAK_WIDTH);
            }
            window.paint_quad(fill(
                Bounds::from_corners(
                    point(left, row.top),
                    point(
                        right.min(self.bounds.right()).max(left),
                        row.top + self.line_height,
                    ),
                ),
                color,
            ));
        }
    }
}

const LINE_BREAK_WIDTH: f32 = 4.;

/// One painted row of a wrapped line; offsets count from the draft's start.
struct VisualRow<'a> {
    line: &'a WrappedLine,
    /// Where the unwrapped line starts.
    offset: usize,
    range: Range<usize>,
    left: Pixels,
    top: Pixels,
    ends_line: bool,
}

impl VisualRow<'_> {
    fn x(&self, index: usize) -> Pixels {
        let layout = &self.line.unwrapped_layout;
        self.left + layout.x_for_index(index - self.offset)
            - layout.x_for_index(self.range.start - self.offset)
    }
}

struct DraftElement(Entity<ComposerInput>);

impl IntoElement for DraftElement {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for DraftElement {
    type RequestLayoutState = ();
    type PrepaintState = Option<DraftLayout>;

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
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let input = self.0.read(cx);
        let text: SharedString = if input.draft.text().is_empty() {
            input.placeholder.clone()
        } else if input.secret {
            "*".repeat(input.draft.text().len()).into()
        } else if let Some((ghost, _)) = &input.decoration.ghost {
            format!("{}{ghost}", input.draft.text()).into()
        } else {
            input.draft.text().to_owned().into()
        };
        let style = Style {
            size: size(relative(1.).into(), gpui::auto()),
            ..Style::default()
        };
        let text_style = window.text_style();
        let line_height = window.line_height();
        let run = text_run(&text, &text_style, text_style.color);
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let layout = window.request_measured_layout(style, move |known, available, window, _| {
            // The editor fills its container, so it has no intrinsic width.
            // A min- or max-content probe gets zero width and one line: an
            // unwrapped answer would size the card as if the draft were one
            // line, and taffy reuses that cached height when the final width
            // matches the width it returned.
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            let Some(width) = width else {
                return size(px(0.), known.height.unwrap_or(line_height));
            };
            let rows = window
                .text_system()
                .shape_text(
                    text.clone(),
                    font_size,
                    std::slice::from_ref(&run),
                    Some(width),
                    None,
                )
                .unwrap_or_default();
            let height = rows
                .iter()
                .fold(px(0.), |height, row| height + row.size(line_height).height);
            size(width, known.height.unwrap_or(height.max(line_height)))
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.0.read(cx);
        let empty = input.draft.text().is_empty();
        let text_len = input.draft.text().len();
        let (text, color) = if empty {
            let muted = cx.try_global::<Theme>().map_or_else(
                || window.text_style().color.opacity(0.5),
                |theme| (input.placeholder_color)(&theme.palette).into(),
            );
            (input.placeholder.clone(), muted)
        } else {
            let text = if input.secret {
                "*".repeat(text_len)
            } else {
                input.draft.text().to_owned()
            };
            (SharedString::from(text), window.text_style().color)
        };
        let text_style = window.text_style();
        let run = text_run(&text, &text_style, color);
        let runs = if let Some(marked) = input.draft.marked() {
            vec![
                TextRun {
                    len: marked.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked.len(),
                    underline: Some(UnderlineStyle {
                        color: Some(color),
                        thickness: px(1.),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: text.len() - marked.end,
                    ..run
                },
            ]
        } else if !empty {
            decorated_runs(input.draft.text(), &input.decoration, run)
        } else {
            vec![run]
        };
        let text = match (
            &input.decoration.ghost,
            empty || input.draft.marked().is_some(),
        ) {
            (Some((ghost, _)), false) => SharedString::from(format!("{text}{ghost}")),
            _ => text,
        };
        let rows = window
            .text_system()
            .shape_text(
                text,
                text_style.font_size.to_pixels(window.rem_size()),
                &runs,
                Some(bounds.size.width),
                None,
            )
            .ok()?
            .into_iter()
            .collect();
        let layout = DraftLayout {
            bounds,
            line_height: window.line_height(),
            rows,
            empty,
            text_len,
        };
        self.0
            .update(cx, |input, _| input.scroll_to_caret(&layout, window));
        Some(layout)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        layout: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let input = self.0.read(cx);
        let focus = input.focus.clone();
        let selection = input.draft.selection();
        let focused = focus.is_focused(window);
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.0.clone()), cx);
        let Some(layout) = layout.take() else { return };
        let style = window.text_style();
        let (highlight, accent) = match cx.try_global::<Theme>() {
            Some(theme) => (
                selection_color(theme),
                theme.palette.alias_state_business_primary.into(),
            ),
            None => (style.color.opacity(0.25), style.color),
        };
        if !selection.is_empty() {
            layout.paint_selection(selection.clone(), highlight, window);
        }
        let mut origin = bounds.origin;
        for row in &layout.rows {
            let _ = row.paint(
                origin,
                layout.line_height,
                TextAlign::Left,
                None,
                window,
                cx,
            );
            origin.y += row.size(layout.line_height).height;
        }
        let position = layout.position(selection.start);
        let line_height = layout.line_height;
        let active = focused && selection.is_empty() && window.is_window_active();
        let (shown, accented) = self.0.update(cx, |input, cx| {
            input.layout = Some(layout);
            let at = (input.draft.caret(), input.draft.text().len());
            let shown = input.caret.blink(active, at, |input| &mut input.caret, cx);
            (shown, input.accent_caret)
        });
        if shown && let Some(position) = position {
            let color = if accented { accent } else { style.color };
            paint_caret(position, line_height, color, window);
        }
        if self.0.read(cx).mouse_selecting.is_some() {
            // Window listeners keep the selection going outside the input.
            let input = self.0.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase.bubble() {
                    input.update(cx, |input, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            input.mouse_drag(event.position, cx);
                        } else {
                            input.mouse_selecting = None;
                        }
                    });
                }
            });
            let input = self.0.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
                input.update(cx, |input, _| input.mouse_selecting = None);
            });
        }
    }
}

/// Split the draft run at the accented token and append the ghost run.
fn decorated_runs(draft: &str, decoration: &Decoration, run: TextRun) -> Vec<TextRun> {
    let mut runs = Vec::with_capacity(3);
    let mut rest = draft.len();
    if let Some((len, color)) = decoration.accent
        && len > 0
        && len <= draft.len()
        && draft.is_char_boundary(len)
    {
        runs.push(TextRun {
            len,
            color,
            ..run.clone()
        });
        rest -= len;
    }
    if rest > 0 {
        runs.push(TextRun {
            len: rest,
            ..run.clone()
        });
    }
    if let Some((ghost, color)) = &decoration.ghost
        && !ghost.is_empty()
    {
        runs.push(TextRun {
            len: ghost.len(),
            color: *color,
            ..run
        });
    }
    runs
}

fn text_run(text: &str, style: &gpui::TextStyle, color: Hsla) -> TextRun {
    TextRun {
        len: text.len(),
        font: style.font(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}
