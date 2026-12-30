use std::ops::Range;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    App, AvailableSpace, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, Hsla, InspectorElementId, IntoElement, KeyDownEvent, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, RenderImage, ScrollHandle,
    Corners, SharedString, Style, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, WrappedLine,
    div, fill, point, px, relative, size,
};

use dsh_client_ui_core::spring::Instant;

use super::{Draft, EnterAction, EnterGesture, Motion};
use dsh_client_ui_core::composer::draft_state::reference_chips;
use crate::{
    app_names::{AppIcons, AppNames, Matcher},
    caret::{Caret, paint_caret, selection_color},
    theme::Theme,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposerInputEvent {
    DraftChanged,
    Submit { modified: bool },
}

/// How long text that appears by itself takes to show.
const FADE: Duration = Duration::from_millis(260);

type DraftGate = Box<dyn FnMut(&Draft) -> bool>;
type PluginHook = Box<dyn Fn(String, &mut Window, &mut App)>;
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
    open_plugin: Option<PluginHook>,
    decoration: Decoration,
    /// Text that appeared by itself, and when: it fades in.
    fresh: Option<(Range<usize>, Instant)>,
    /// The scroller around the input, the caret and draft length it last moved
    /// for, and its height then.
    scroller: Option<(ScrollHandle, (usize, usize), Pixels)>,
    /// Set in a message box, which marks application names.
    app_names: Option<Matcher>,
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
            open_plugin: None,
            decoration: Decoration::default(),
            fresh: None,
            scroller: None,
            app_names: None,
        }
    }

    /// Mark the [`AppNames`] written here; the draft text is unchanged.
    pub fn mark_app_names(&mut self) {
        self.app_names = Some(Matcher::default());
    }

    /// The draft ranges to mark.
    fn named_apps(&mut self, names: Option<&std::sync::Arc<[SharedString]>>) -> Vec<Range<usize>> {
        match (&mut self.app_names, names) {
            (Some(matcher), Some(names)) if !self.secret => matcher.update(self.draft.text(), names).to_vec(),
            _ => Vec::new(),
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

    /// Keep the caret in view of the scroller around this input as it moves, and
    /// as the scroller gets smaller.
    pub fn follow_caret(&mut self, scroller: ScrollHandle) {
        self.scroller = Some((scroller, (0, 0), px(0.)));
    }

    fn scroll_to_caret(&mut self, layout: &DraftLayout, window: &Window) {
        let state = (self.draft.caret(), self.draft.text().len());
        let Some((scroller, seen, height)) = &mut self.scroller else {
            return;
        };
        let view = scroller.bounds();
        let smaller = view.size.height < std::mem::replace(height, view.size.height);
        if std::mem::replace(seen, state) == state && !smaller {
            return;
        }
        let Some(caret) = layout.position(state.0) else {
            return;
        };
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
        window.request_frame_here();
    }

    pub fn draft(&self) -> &Draft {
        &self.draft
    }

    pub fn set_draft(&mut self, draft: Draft, cx: &mut Context<Self>) {
        self.draft = draft;
        self.edited(true, cx);
    }

    /// Fade in the bytes of `range`, which the owner has just written.
    pub fn fade_in(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.fresh = (!range.is_empty()).then(|| (range, Instant::now()));
        cx.notify();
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

    /// Only conversation owners install navigation; ordinary text fields stay inert.
    pub fn set_open_plugin(&mut self, hook: impl Fn(String, &mut Window, &mut App) + 'static) {
        self.open_plugin = Some(Box::new(hook));
    }

    fn plugin_click(&mut self, event: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let gpui::ClickEvent::Mouse(click) = event else { return };
        if !event.standard_click() || event.click_count() != 1 || event.modifiers().shift
            || !self.draft.selection().is_empty() { return; }
        let (Some(layout), Some(open)) = (&self.layout, &self.open_plugin) else { return };
        let Some(range) = layout.reference_at(click.down.position) else { return };
        if layout.reference_at(click.up.position) != Some(range.clone()) { return; }
        if let Some(name) = self.draft.text().get(range)
            .and_then(dsh_client_ui_core::composer::plugin::package_of_mention)
        {
            cx.stop_propagation();
            open(name, window, cx);
        }
    }

    fn edited(&mut self, changed: bool, cx: &mut Context<Self>) {
        self.preferred_x = None;
        if changed {
            self.fresh = None;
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
        if self.open_plugin.is_some() {
            input.id(("reference-input", cx.entity_id()))
                .on_click(cx.listener(Self::plugin_click)).into_any_element()
        } else {
            input.into_any_element()
        }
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

    fn select_range(&mut self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>) -> bool {
        let range = self.draft.range_from_utf16(range);
        self.draft.select_to(range.start, false);
        self.draft.select_to(range.end, true);
        self.caret.restart();
        self.edited(false, cx);
        true
    }
}

struct DraftLayout {
    bounds: Bounds<Pixels>,
    line_height: Pixels,
    rows: Vec<WrappedLine>,
    empty: bool,
    /// Shown byte length; ghost text after it never takes the caret.
    text_len: usize,
    /// Draft offsets against the shown text, which draws references folded.
    folds: Folds,
    /// Shown ranges of application names, each drawn in a box.
    apps: Vec<Range<usize>>,
    /// Where the room for an icon starts in the shown text, and the icon.
    icons: Vec<(usize, std::sync::Arc<RenderImage>)>,
    font_size: Pixels,
}

impl DraftLayout {
    /// Where the caret at draft offset `index` is drawn.
    fn position(&self, index: usize) -> Option<Point<Pixels>> {
        self.shown_position(self.folds.to_shown(index))
    }

    /// Test actual glyph bounds, not the closest caret (also returned for empty space).
    fn reference_at(&self, position: Point<Pixels>) -> Option<Range<usize>> {
        let row = self.visual_rows().find(|row| {
            row.top <= position.y && position.y < row.top + self.line_height
        })?;
        self.folds.spans.iter().find_map(|(draft, shown)| {
            let start = shown.start.max(row.range.start);
            let end = shown.end.min(row.range.end);
            (!draft.is_empty() && start < end && row.x(start) <= position.x && position.x < row.x(end))
                .then(|| draft.clone())
        })
    }

    /// The draft offset nearest `position`.
    fn index(&self, position: Point<Pixels>) -> usize {
        self.folds.to_draft(self.shown_index(position))
    }

    /// Paint the selection of the draft `range`.
    fn paint_selection(&self, range: Range<usize>, color: Hsla, window: &mut Window) {
        let range = self.folds.to_shown(range.start)..self.folds.to_shown(range.end);
        self.paint_shown_selection(range, color, window);
    }

    /// The boxes behind application names, one for each row a name is on.
    fn paint_apps(&self, color: Hsla, window: &mut Window) {
        for app in &self.apps {
            for row in self.visual_rows() {
                let start = app.start.max(row.range.start);
                let end = app.end.min(row.range.end);
                if start >= end {
                    continue;
                }
                let bounds = Bounds::from_corners(
                    point(row.x(start) - px(2.), row.top + px(1.)),
                    point(row.x(end) + px(2.), row.top + self.line_height - px(1.)),
                );
                window.paint_smooth_quad(fill(bounds, color).corner_radii(px(5.)));
            }
        }
    }

    fn paint_icons(&self, window: &mut Window) {
        for (at, icon) in &self.icons {
            let Some(row) = self.visual_rows().find(|row| row.range.contains(at)) else {
                continue;
            };
            // As in a sent message: as large as the text, 2px into its room.
            let origin = point(row.x(*at) + px(2.), row.top + (self.line_height - self.font_size) / 2.);
            let bounds = Bounds { origin, size: size(self.font_size, self.font_size) };
            let _ = window.paint_image(bounds, Corners::all(px(3.)), icon.clone(), 0, false);
        }
    }

    fn shown_position(&self, index: usize) -> Option<Point<Pixels>> {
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

    fn shown_index(&self, mut position: Point<Pixels>) -> usize {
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

    fn paint_shown_selection(&self, range: Range<usize>, color: Hsla, window: &mut Window) {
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
        let names = cx.try_global::<AppNames>().map(|names| names.0.clone());
        let apps = self.0.update(cx, |input, _| input.named_apps(names.as_ref()));
        let input = self.0.read(cx);
        let text: SharedString = if input.draft.text().is_empty() {
            input.placeholder.clone()
        } else if input.secret {
            "*".repeat(input.draft.text().len()).into()
        } else {
            let folds = Folds::with_slots(&input.draft, &slots(input.draft.text(), &apps, cx));
            match &input.decoration.ghost {
                Some((ghost, _)) => format!("{}{ghost}", folds.display).into(),
                None => folds.display.into(),
            }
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
        let names = cx.try_global::<AppNames>().map(|names| names.0.clone());
        let apps = self.0.update(cx, |input, _| input.named_apps(names.as_ref()));
        let input = self.0.read(cx);
        let empty = input.draft.text().is_empty();
        let folds = if empty || input.secret {
            Folds::none(input.draft.text())
        } else {
            Folds::with_slots(&input.draft, &slots(input.draft.text(), &apps, cx))
        };
        let icons = folds.icons(input.draft.text(), &apps, cx);
        let text_len = folds.display.len();
        let apps: Vec<_> =
            apps.into_iter().map(|app| folds.to_shown(app.start)..folds.to_shown(app.end)).collect();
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
                folds.display.clone()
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
            let runs = decorated_runs(input.draft.text(), &input.decoration, run);
            let runs = match &input.fresh {
                Some((range, at)) if at.elapsed() < FADE && !crate::surface::reduced_motion() => {
                    window.request_frame_here();
                    let shown = at.elapsed().as_secs_f32() / FADE.as_secs_f32();
                    faded(runs, range, 1.0 - (1.0 - shown).powi(2))
                }
                _ => runs,
            };
            let reference = cx.try_global::<Theme>().map_or(color, |theme| {
                theme.palette.alias_state_business_primary.into()
            });
            folds.runs(runs, reference)
        } else {
            vec![run]
        };
        let runs = match cx.try_global::<Theme>() {
            Some(theme) if !apps.is_empty() => {
                tinted(runs, &apps, theme.palette.alias_state_business_primary.into())
            }
            _ => runs,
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
            folds,
            apps,
            icons,
            font_size: text_style.font_size.to_pixels(window.rem_size()),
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
        layout.paint_apps(accent.opacity(APP_FILL), window);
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
        layout.paint_icons(window);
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

/// The draft as drawn: each reference token (see [`reference_chips`]) shows
/// as its decoded label or last path segment, in the reference color.
#[derive(Default)]
struct Folds {
    display: String,
    /// Each token's draft range and the range of its label in `display`.
    spans: Vec<(Range<usize>, Range<usize>)>,
}

impl Folds {
    fn none(text: &str) -> Self {
        Self { display: text.to_owned(), spans: Vec::new() }
    }

    /// Folds of `draft`; none while an input method composes, so the marked
    /// range keeps draft offsets.
    #[cfg(test)]
    fn of(draft: &Draft) -> Self {
        Self::with_slots(draft, &[])
    }

    /// Also makes room for an icon at each of the draft offsets `slots`, which
    /// are in order.
    fn with_slots(draft: &Draft, slots: &[usize]) -> Self {
        let text = draft.text();
        if draft.marked().is_some() {
            return Self::none(text);
        }
        let mut folds = Self::default();
        let mut at = 0;
        let mut slots = slots.iter().copied().peekable();
        for (token, label) in reference_chips(text) {
            while let Some(slot) = slots.next_if(|slot| *slot < token.start) {
                folds.slot(text, &mut at, slot);
            }
            folds.display.push_str(&text[at..token.start]);
            let start = folds.display.len();
            if let Some(label) = label {
                folds.display.push_str(&label);
            } else {
                let path = text[token.start + 1..token.end].trim_matches('"');
                let name = path.split(['/', '\\']).filter(|part| !part.is_empty()).next_back().unwrap_or(path);
                folds.display.push_str(name);
                if path.ends_with('/') {
                    folds.display.push('/');
                }
            }
            folds.spans.push((token.clone(), start..folds.display.len()));
            at = token.end;
            while slots.next_if(|slot| *slot < token.end).is_some() {}
        }
        for slot in slots {
            folds.slot(text, &mut at, slot);
        }
        folds.display.push_str(&text[at..]);
        folds
    }

    /// A span that is empty in the draft, so no caret gets into it.
    fn slot(&mut self, text: &str, at: &mut usize, slot: usize) {
        self.display.push_str(&text[*at..slot]);
        let start = self.display.len();
        self.display.push_str(APP_SLOT);
        self.spans.push((slot..slot, start..self.display.len()));
        *at = slot;
    }

    /// The icons that are there, each at the shown start of its room.
    fn icons(&self, text: &str, apps: &[Range<usize>], cx: &App) -> Vec<(usize, std::sync::Arc<RenderImage>)> {
        let Some(icons) = cx.try_global::<AppIcons>() else {
            return Vec::new();
        };
        self.spans
            .iter()
            .filter(|(draft, _)| draft.is_empty())
            .filter_map(|(draft, shown)| {
                let app = apps.iter().find(|app| app.start == draft.start)?;
                Some((shown.start, icons.of(&text[app.clone()])??))
            })
            .collect()
    }

    /// The shown offset of draft offset `index`; inside a token it is the label's end.
    fn to_shown(&self, index: usize) -> usize {
        let mut shift = 0isize;
        for (draft, shown) in &self.spans {
            // At the draft offset of an empty span the caret stays before it.
            if index >= draft.end && index > draft.start {
                shift += shown.len() as isize - draft.len() as isize;
            } else if index > draft.start {
                return shown.end;
            } else {
                break;
            }
        }
        index.saturating_add_signed(shift)
    }

    /// The draft offset of shown offset `index`; inside a label it is the
    /// nearer edge of its token.
    fn to_draft(&self, index: usize) -> usize {
        let mut shift = 0isize;
        for (draft, shown) in &self.spans {
            if index >= shown.end {
                shift += draft.len() as isize - shown.len() as isize;
            } else if index > shown.start {
                return if index - shown.start < shown.end - index { draft.start } else { draft.end };
            } else {
                break;
            }
        }
        index.saturating_add_signed(shift)
    }

    /// Draft-offset `runs` (a ghost run may follow the draft) as runs over the
    /// shown text, each label one run in `color`.
    fn runs(&self, runs: Vec<TextRun>, color: Hsla) -> Vec<TextRun> {
        if self.spans.is_empty() {
            return runs;
        }
        let mut out = Vec::with_capacity(runs.len() + 2 * self.spans.len());
        let mut spans = self.spans.iter().peekable();
        let mut at = 0;
        for run in runs {
            let end = at + run.len;
            while at < end {
                match spans.peek() {
                    Some((draft, shown)) if draft.start <= at => {
                        if draft.start == at {
                            out.push(TextRun { len: shown.len(), color, ..run.clone() });
                        }
                        let skip = draft.end.min(end);
                        if skip >= draft.end {
                            spans.next();
                        }
                        at = skip;
                    }
                    Some((draft, _)) => {
                        let stop = draft.start.min(end);
                        out.push(TextRun { len: stop - at, ..run.clone() });
                        at = stop;
                    }
                    None => {
                        out.push(TextRun { len: end - at, ..run.clone() });
                        at = end;
                    }
                }
            }
        }
        out
    }
}

/// Room for an application's icon, as wide as `REFERENCE_SLOT` of a sent
/// message. No line breaks within it, and the joiner at its end also keeps a
/// Chinese or Japanese name beside it.
const APP_SLOT: &str = "\u{2003}\u{2009}\u{2006}\u{200A}\u{200D}";

/// The draft offsets of the names in `apps` that have room for an icon.
fn slots(text: &str, apps: &[Range<usize>], cx: &App) -> Vec<usize> {
    let Some(icons) = cx.try_global::<AppIcons>() else {
        return Vec::new();
    };
    apps.iter().filter(|app| icons.of(&text[(*app).clone()]).is_some()).map(|app| app.start).collect()
}

/// How strong the blue behind an application name is.
const APP_FILL: f32 = 0.12;

/// Draw the text in `ranges`, which are in order, in `color`.
fn tinted(runs: Vec<TextRun>, ranges: &[Range<usize>], color: Hsla) -> Vec<TextRun> {
    let mut at = 0;
    let mut out = Vec::with_capacity(runs.len() + 2 * ranges.len());
    for run in runs {
        let end = at + run.len;
        for range in ranges {
            let from = range.start.clamp(at, end);
            let to = range.end.clamp(from, end);
            if from < to {
                if at < from {
                    out.push(TextRun { len: from - at, ..run.clone() });
                }
                out.push(TextRun { len: to - from, color, ..run.clone() });
                at = to;
            }
        }
        if at < end {
            out.push(TextRun { len: end - at, ..run.clone() });
        }
        at = end;
    }
    out
}

/// Multiply the opacity of the text in `range` by `shown`.
fn faded(runs: Vec<TextRun>, range: &Range<usize>, shown: f32) -> Vec<TextRun> {
    let mut at = 0;
    let mut out = Vec::with_capacity(runs.len() + 2);
    for run in runs {
        let (start, end) = (at, at + run.len);
        at = end;
        let from = range.start.clamp(start, end);
        let to = range.end.clamp(from, end);
        for (len, opacity) in [(from - start, 1.0), (to - from, shown), (end - to, 1.0)] {
            if len > 0 {
                out.push(TextRun { len, color: run.color.opacity(opacity), ..run.clone() });
            }
        }
    }
    out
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_fresh_text_fades() {
        let run = |len| TextRun {
            len,
            font: gpui::font("x"),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = faded(vec![run(4), run(6)], &(2..7), 0.5);
        let parts: Vec<_> = runs.iter().map(|run| (run.len, run.color.a)).collect();
        assert_eq!(parts, [(2, 1.0), (2, 0.5), (3, 0.5), (3, 1.0)]);
        assert_eq!(faded(vec![run(4)], &(4..9), 0.5).len(), 1);
    }

    #[test]
    fn only_the_named_text_is_tinted() {
        let run = |len| TextRun {
            len,
            font: gpui::font("x"),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = tinted(vec![run(4), run(8)], &[1..2, 3..6, 8..12], gpui::white());
        let parts: Vec<_> = runs.iter().map(|run| (run.len, run.color == gpui::white())).collect();
        assert_eq!(
            parts,
            [(1, false), (1, true), (1, false), (1, true), (2, true), (2, false), (4, true)]
        );
    }

    #[gpui::test]
    fn a_marked_name_stays_the_text_that_was_typed(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| cx.set_global(AppNames(crate::app_names::sorted([SharedString::from("Spotify")]))));
        let typed = "use computer use spotify  now";
        let (form, cx) = cx.add_window_view(|_, cx| Form {
            field: cx.new(|cx| {
                let mut field = ComposerInput::new(Draft::new(typed), "", cx);
                field.mark_app_names();
                field
            }),
            scroll: ScrollHandle::new(),
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear());
        form.update(cx, |form, cx| {
            let field = form.field.read(cx);
            assert_eq!(field.draft().text(), typed);
            assert_eq!(field.layout.as_ref().map(|layout| layout.apps.clone()), Some(vec![17..24]));
        });
    }

    #[test]
    fn the_room_for_an_icon_takes_no_caret() {
        let text = "a Spotify b";
        let folds = Folds::with_slots(&Draft::new(text), &[2]);
        let room = APP_SLOT.len();
        assert_eq!(folds.display, format!("a {APP_SLOT}Spotify b"));
        for (draft, shown) in [(0, 0), (2, 2), (3, 3 + room), (9, 9 + room), (text.len(), text.len() + room)] {
            assert_eq!(folds.to_shown(draft), shown);
            assert_eq!(folds.to_draft(shown), draft);
        }
        // Anywhere on the icon is before the name.
        for (inside, _) in APP_SLOT.char_indices() {
            assert_eq!(folds.to_draft(2 + inside), 2);
        }
        assert_eq!(folds.to_draft(2 + room), 2);
    }

    #[gpui::test]
    fn names_with_icons_keep_the_typed_text_and_their_line(cx: &mut gpui::TestAppContext) {
        let names = ["Spotify", "Chrome"].map(SharedString::from);
        cx.update(|cx| {
            cx.set_global(AppIcons(names.iter().map(|name| (name.clone(), None)).collect()));
            cx.set_global(AppNames(crate::app_names::sorted(names)));
        });
        let typed = "open Spotify Chrome";
        let (form, cx) = cx.add_window_view(|_, cx| Form {
            field: cx.new(|cx| {
                let mut field = ComposerInput::new(Draft::new(typed), "", cx);
                field.mark_app_names();
                field
            }),
            scroll: ScrollHandle::new(),
        });
        let mut wrapped = false;
        for width in (60..=900).rev().step_by(10) {
            cx.simulate_resize(gpui::size(px(width as f32), px(700.0)));
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear());
            form.update(cx, |form, cx| {
                let field = form.field.read(cx);
                assert_eq!(field.draft().text(), typed);
                let layout = field.layout.as_ref().unwrap();
                assert_eq!(layout.apps.len(), 2);
                let em = layout.position(1).unwrap().x - layout.position(0).unwrap().x;
                for (app, end) in layout.apps.iter().zip([12, 19]) {
                    // The room and a name of seven letters fit on such a line.
                    if layout.bounds.size.width >= em * 14. {
                        let icon = layout.shown_position(app.start).unwrap();
                        assert_eq!(icon.y, layout.shown_position(app.start + APP_SLOT.len() + 1).unwrap().y);
                        assert_eq!(icon.y, layout.position(end).unwrap().y, "{width}");
                        // A click on the icon lands before the name.
                        let on_icon = icon + point(em, layout.line_height / 2.);
                        assert_eq!(layout.index(on_icon), if end == 12 { 5 } else { 13 });
                    }
                }
                if width == 900 {
                    assert_eq!(layout.position(5).unwrap().y, layout.position(19).unwrap().y);
                }
                wrapped |= layout.position(0).unwrap().y < layout.position(19).unwrap().y;
            });
        }
        assert!(wrapped, "a width was narrow enough to wrap");
    }

    /// A field far down in a page that scrolls.
    struct Form {
        field: Entity<ComposerInput>,
        scroll: ScrollHandle,
    }

    impl Render for Form {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("form")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child(div().flex_none().h(px(500.0)))
                .child(div().line_height(px(20.0)).child(self.field.clone()))
                .child(div().flex_none().h(px(500.0)))
        }
    }

    #[gpui::test]
    fn a_field_that_the_keyboard_covers_comes_into_view(cx: &mut gpui::TestAppContext) {
        let (form, cx) = cx.add_window_view(|_, cx| Form {
            field: cx.new(|cx| ComposerInput::new(Draft::new("name"), "", cx)),
            scroll: ScrollHandle::new(),
        });
        cx.simulate_resize(gpui::size(px(390.0), px(700.0)));
        form.update_in(cx, |form, window, cx| {
            let focus = form.field.read(cx).focus.clone();
            focus.focus(window);
            cx.notify();
        });
        cx.run_until_parked();
        cx.reveal_caret();
        let offset = |cx: &mut gpui::VisualTestContext| form.update(cx, |form, _| form.scroll.offset().y);
        assert_eq!(offset(cx), px(0.0), "it is in view");
        cx.simulate_resize(gpui::size(px(390.0), px(360.0)));
        cx.run_until_parked();
        cx.reveal_caret();
        // The row ends at 520, and 16 stay free above the page's edge at 360.
        assert_eq!(offset(cx), px(-176.0));
    }

    #[test]
    fn mixed_reference_labels_preserve_draft_offsets_and_ime_text() {
        let text = r"🦀 @[请看 @/a \] \\](dsh-session:IsOpIg)@[插件](dsh-plugin:@org/pkg) @/a/b!";
        let mut draft = Draft::new(text);
        let folds = Folds::of(&draft);
        assert_eq!(folds.display, r"🦀 请看 @/a ] \@插件 b!");
        assert_eq!(folds.spans.len(), 3);
        for (raw, shown) in &folds.spans {
            assert_eq!(folds.to_draft(shown.start), raw.start);
            assert_eq!(folds.to_draft(shown.end), raw.end);
            assert_eq!(folds.to_shown(raw.start), shown.start);
            assert_eq!(folds.to_shown(raw.end), shown.end);
        }
        assert_eq!(folds.to_draft(folds.display.len()), text.len());
        // Keep the IME text outside the unquoted filename: ! is only
        // trimmed as punctuation when it ends a word.
        draft.mark_text(None, " 好", None);
        assert_eq!(Folds::of(&draft).display, draft.text());
        draft.finish_composition();
        let committed = Folds::of(&draft);
        assert_eq!(committed.display, format!("{} 好", folds.display));
        assert_eq!(committed.spans, folds.spans);
    }

    #[test]
    fn ime_text_adjacent_to_path_makes_punctuation_part_of_the_filename() {
        let mut draft = Draft::new("@/a/b!");
        assert_eq!(Folds::of(&draft).spans, [(0..5, 0..1)]);
        draft.mark_text(None, "好", None);
        assert_eq!(Folds::of(&draft).display, "@/a/b!好");
        draft.finish_composition();
        let committed = Folds::of(&draft);
        assert_eq!(committed.display, "b!好");
        assert_eq!(committed.spans, [(0..9, 0..5)]);
    }

    #[test]
    fn a_reference_shows_as_its_name_in_the_reference_color() {
        let draft = Draft::new(r#"see @"/tmp/My Folder/" ok"#);
        let folds = Folds::of(&draft);
        assert_eq!(folds.display, "see My Folder/ ok");
        // Draft offsets: the token is 4..22; its label is 4..14.
        assert_eq!(folds.to_shown(4), 4);
        assert_eq!(folds.to_shown(22), 14);
        assert_eq!(folds.to_shown(25), 17);
        assert_eq!(folds.to_draft(5), 4);
        assert_eq!(folds.to_draft(13), 22);
        assert_eq!(folds.to_draft(17), 25);
        let run = |len| TextRun {
            len,
            font: gpui::font("x"),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let blue = gpui::blue();
        let runs = folds.runs(vec![run(10), run(15)], blue);
        let parts: Vec<_> = runs.iter().map(|run| (run.len, run.color == blue)).collect();
        assert_eq!(parts, [(4, false), (10, true), (3, false)]);
    }
}
