//! Plain-text draft state, caret/selection/undo rules, IME composition and Enter policy.

#[cfg(not(target_arch = "wasm32"))]
use web_time::Instant;
use std::{collections::VecDeque, ops::Range};
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

use unicode_segmentation::UnicodeSegmentation;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    DocumentStart,
    DocumentEnd,
}

#[derive(Clone, Debug, Default)]
struct Snapshot {
    text: String,
    anchor: usize,
    head: usize,
}

/// Selection and caret offsets are UTF-8 bytes; IME methods accept UTF-16 units.
#[derive(Default)]
pub struct Draft {
    current: Snapshot,
    marked: Option<Range<usize>>,
    composition_start: Option<Snapshot>,
    composition_ended_at: Option<Instant>,
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
}

impl Draft {
    pub fn new(text: &str) -> Self {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let head = text.len();
        Self {
            current: Snapshot {
                text,
                anchor: head,
                head,
            },
            ..Self::default()
        }
    }

    pub fn text(&self) -> &str {
        &self.current.text
    }

    pub fn caret(&self) -> usize {
        self.current.head
    }

    pub fn selection(&self) -> Range<usize> {
        self.current.anchor.min(self.caret())..self.current.anchor.max(self.caret())
    }

    pub fn selection_reversed(&self) -> bool {
        self.caret() < self.current.anchor
    }

    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    pub fn is_composing(&self) -> bool {
        self.composition_start.is_some()
    }

    /// Composition guard trusted by keyboard arbitration. Safari can deliver
    /// the composition-closing Enter just after compositionend; keep the guard
    /// for the oracle's ten millisecond window.
    pub fn composition_guard(&self) -> bool {
        self.is_composing()
            || self
                .composition_ended_at
                .is_some_and(|ended| ended.elapsed() < std::time::Duration::from_millis(10))
    }

    /// Testable form of [`Draft::composition_guard`] at an explicit instant.
    pub fn composition_guard_at(&self, now: Instant) -> bool {
        self.is_composing()
            || self.composition_ended_at.is_some_and(|ended| {
                now.checked_duration_since(ended)
                    .is_some_and(|elapsed| elapsed < std::time::Duration::from_millis(10))
            })
    }

    /// Move to a shaped byte offset (rounded down to the nearest grapheme boundary).
    pub fn select_to(&mut self, offset: usize, extend: bool) {
        self.finish_composition();
        let offset = if offset >= self.text().len() {
            self.text().len()
        } else {
            self.text()
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .take_while(|i| *i <= offset)
                .last()
                .unwrap_or(0)
        };
        let offset = self.out_of_reference(offset, None);
        self.current.head = offset;
        if !extend {
            self.current.anchor = offset;
        }
    }

    /// The word, run of spaces or punctuation mark at `offset`. At the end of
    /// a line it is the one before.
    pub fn word_at(&self, offset: usize) -> Range<usize> {
        if let Some(chip) = reference_tokens(self.text()).into_iter().find(|r| r.contains(&offset)) {
            return chip;
        }
        let line = self.line_at(offset);
        self.text()[line.clone()]
            .split_word_bound_indices()
            .map(|(i, word)| line.start + i..line.start + i + word.len())
            .take_while(|word| word.start <= offset)
            .last()
            .unwrap_or(line)
    }

    /// The text between the line breaks around `offset`.
    pub fn line_at(&self, offset: usize) -> Range<usize> {
        let text = self.text();
        let start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
        start..text[offset..].find('\n').map_or(text.len(), |i| offset + i)
    }

    pub fn select_all(&mut self) {
        self.finish_composition();
        self.current.anchor = 0;
        self.current.head = self.text().len();
    }

    fn destination(&self, motion: Motion) -> usize {
        let head = self.caret();
        let destination = self.unsnapped_destination(motion);
        self.out_of_reference(destination, Some(destination < head))
    }

    /// The edge of the reference `offset` falls inside: its start when moving
    /// back, its end when moving forward, else the nearer one.
    fn out_of_reference(&self, offset: usize, back: Option<bool>) -> usize {
        reference_tokens(self.text())
            .into_iter()
            .find(|token| token.start < offset && offset < token.end)
            .map_or(offset, |token| {
                let back = back.unwrap_or(offset - token.start < token.end - offset);
                if back { token.start } else { token.end }
            })
    }

    fn unsnapped_destination(&self, motion: Motion) -> usize {
        let head = self.caret();
        let text = self.text();
        match motion {
            Motion::Left => text
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .take_while(|i| *i < head)
                .last()
                .unwrap_or(0),
            Motion::Right => text
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .find(|i| *i > head)
                .unwrap_or(text.len()),
            Motion::WordLeft => text
                .unicode_word_indices()
                .map(|(i, _)| i)
                .take_while(|i| *i < head)
                .last()
                .unwrap_or(0),
            Motion::WordRight => text
                .unicode_word_indices()
                .map(|(i, word)| i + word.len())
                .find(|i| *i > head)
                .unwrap_or(text.len()),
            Motion::LineStart => text[..head].rfind('\n').map_or(0, |i| i + 1),
            Motion::LineEnd => text[head..].find('\n').map_or(text.len(), |i| head + i),
            Motion::DocumentStart => 0,
            Motion::DocumentEnd => text.len(),
        }
    }

    pub fn move_caret(&mut self, motion: Motion, extend: bool) {
        let selection = self.selection();
        let offset = match (motion, extend || selection.is_empty()) {
            (Motion::Left, false) => selection.start,
            (Motion::Right, false) => selection.end,
            _ => self.destination(motion),
        };
        self.select_to(offset, extend);
    }

    pub fn delete(&mut self, motion: Motion) -> bool {
        self.finish_composition();
        let range = self.selection();
        let range = if range.is_empty() {
            let other = self.destination(motion);
            range.start.min(other)..range.end.max(other)
        } else {
            range
        };
        self.replace(range, "")
    }

    /// Insert typed or pasted text; normalize clipboard line endings.
    pub fn insert(&mut self, text: &str) -> bool {
        self.finish_composition();
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        self.replace(self.selection(), &text)
    }

    pub fn range_from_utf16(&self, range: Range<usize>) -> Range<usize> {
        byte_range(self.text(), range)
    }

    pub fn range_to_utf16(&self, range: Range<usize>) -> Range<usize> {
        self.utf16_offset(range.start)..self.utf16_offset(range.end)
    }

    pub fn utf16_offset(&self, offset: usize) -> usize {
        let mut end = offset.min(self.text().len());
        while !self.text().is_char_boundary(end) {
            end -= 1;
        }
        self.text()[..end].encode_utf16().count()
    }

    /// Replace an explicit platform range, the marked text, or the selection, in that order.
    pub fn commit_text(&mut self, range: Option<Range<usize>>, text: &str) -> bool {
        let range = self.replacement_range(range);
        if self.is_composing() {
            let changed = self.replace_without_history(range, text);
            self.finish_composition();
            changed
        } else {
            self.replace(range, text)
        }
    }

    /// The selection supplied by the platform is relative to the newly marked text.
    pub fn mark_text(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
    ) -> bool {
        let range = self.replacement_range(range);
        if self.composition_start.is_none() {
            self.composition_start = Some(self.current.clone());
        }
        let start = range.start;
        let changed = self.replace_without_history(range, text);
        self.marked = (!text.is_empty()).then_some(start..start + text.len());
        if let Some(selected) = selected {
            let selected = byte_range(text, selected);
            self.current.anchor = start + selected.start;
            self.current.head = start + selected.end;
        }
        changed
    }

    pub fn finish_composition(&mut self) {
        self.marked = None;
        if let Some(before) = self.composition_start.take() {
            self.composition_ended_at = Some(Instant::now());
            if before.text != self.current.text {
                self.record(before);
            }
            self.snap_selection();
        }
    }

    // Text edits can close a previously incomplete mention around the caret.
    // A platform caret in its clipboard expansion belongs to the trailing edge.
    fn snap_selection(&mut self) {
        if !self.text().contains("@[") {
            return;
        }
        let reversed = self.selection_reversed();
        let range = self.atomic_range(self.selection());
        self.current.anchor = if reversed { range.end } else { range.start };
        self.current.head = if reversed { range.start } else { range.end };
    }

    pub fn undo(&mut self) -> bool {
        self.finish_composition();
        let Some(previous) = self.undo.pop_back() else {
            return false;
        };
        self.redo
            .push(std::mem::replace(&mut self.current, previous));
        true
    }

    pub fn redo(&mut self) -> bool {
        self.finish_composition();
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo
            .push_back(std::mem::replace(&mut self.current, next));
        true
    }

    fn replacement_range(&self, explicit: Option<Range<usize>>) -> Range<usize> {
        explicit
            .map(|range| {
                let bytes = self.range_from_utf16(range);
                if self.is_composing() { bytes } else { self.atomic_range(bytes) }
            })
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection())
    }

    /// Expand a platform replacement intersecting a chip, never a read-only
    /// UTF-16 query. During composition the marked text is unfurled instead.
    fn atomic_range(&self, mut range: Range<usize>) -> Range<usize> {
        for chip in reference_tokens(self.text()) {
            if chip.start < range.start && range.start < chip.end {
                range.start = if range.is_empty() { chip.end } else { chip.start };
            }
            if chip.start < range.end && range.end < chip.end {
                range.end = chip.end;
            }
        }
        range
    }

    fn replace(&mut self, range: Range<usize>, text: &str) -> bool {
        let before = self.current.clone();
        let changed = self.replace_without_history(range, text);
        self.snap_selection();
        if changed {
            self.record(before);
        }
        changed
    }

    fn replace_without_history(&mut self, range: Range<usize>, text: &str) -> bool {
        let head = range.start + text.len();
        let changed = self.text()[range.clone()] != *text;
        if changed {
            self.current.text.replace_range(range, text);
        }
        self.current.anchor = head;
        self.current.head = head;
        changed
    }

    fn record(&mut self, snapshot: Snapshot) {
        const HISTORY_LIMIT: usize = 100;
        if self.undo.len() == HISTORY_LIMIT {
            self.undo.pop_front();
        }
        self.undo.push_back(snapshot);
        self.redo.clear();
    }
}

/// A session payload is unpadded base64url of the canonical JSON string.
/// Validate both unused bits and the JSON spelling: malformed links must
/// remain ordinary editable text, not silently disappear behind a label.
fn session_label(payload: &str, label: String) -> Option<String> {
    let mut bytes = Vec::with_capacity(payload.len());
    let (mut buffer, mut bits) = (0u16, 0);
    for byte in payload.bytes() {
        let digit = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        buffer = buffer << 6 | u16::from(digit);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    if bits == 6 || buffer != 0 {
        return None;
    }
    let id: String = serde_json::from_slice(&bytes).ok()?;
    if serde_json::to_vec(&id).ok()? != bytes {
        return None;
    }
    Some(if label.is_empty() { id } else { label })
}

/// Ordered, disjoint draft byte ranges, with decoded labels for Markdown
/// references. File labels are derived from the path by the view.
pub fn reference_chips(text: &str) -> Vec<(Range<usize>, Option<String>)> {
    let mut chips: Vec<_> = file_references(text)
        .into_iter()
        .map(|r| (r, None))
        .collect();
    let mut from = 0;
    while let Some((range, uri, label)) = super::plugin::next_raw_mention(text, from) {
        from = range.end;
        let label = if let Some(payload) = uri.strip_prefix("dsh-session:") {
            let Some(label) = session_label(payload, label) else {
                continue;
            };
            label
        } else if let Some(name) = uri.strip_prefix("dsh-plugin:") {
            if !super::plugin::is_plugin_package_name(name) {
                continue;
            }
            format!("@{}", if label.is_empty() { name } else { &label })
        } else {
            continue;
        };
        if !label.trim().is_empty() && !label.contains(['\r', '\n']) {
            chips.push((range, Some(label)));
        }
    }
    // A quoted path may contain a mention and a mention label may contain
    // an absolute path. Only the outermost spelling owns those bytes.
    chips.sort_unstable_by_key(|(r, _)| r.start);
    let mut end = 0;
    chips.retain(|(range, _)| {
        if range.start < end {
            return false;
        }
        end = range.end;
        true
    });
    chips
}

/// Byte ranges of exactly the references the composer displays atomically.
pub fn reference_tokens(text: &str) -> Vec<Range<usize>> {
    if !text.contains("@[") {
        return file_references(text);
    }
    reference_chips(text).into_iter().map(|(r, _)| r).collect()
}

/// Byte ranges of absolute-path `@` mentions (`@/abs/path` or `@"/abs path"`)
/// that start the text or follow whitespace. The composer draws each as its
/// last path segment, and the caret moves over and deletes it as one unit, as
/// the oracle's file and folder reference chips behave. An unquoted mention
/// ends at whitespace, without trailing sentence punctuation.
fn file_references(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut previous: Option<char> = None;
    for (start, c) in text.char_indices() {
        let starts = c == '@' && previous.is_none_or(char::is_whitespace);
        previous = Some(c);
        if !starts || found.last().is_some_and(|token: &Range<usize>| start < token.end) {
            continue;
        }
        let rest = &text[start + 1..];
        if rest.starts_with('[') {
            continue;
        }
        let (path, len) = if let Some(body) = rest.strip_prefix('"') {
            let Some(close) = body.find(['"', '\n']).filter(|end| body[*end..].starts_with('"')) else {
                continue;
            };
            (&body[..close], close + 3)
        } else {
            let token = rest.find(char::is_whitespace).map_or(rest, |end| &rest[..end]);
            let token = token.trim_end_matches(['.', ',', ';', ':', '!', '?', '，', '。', '；', '：', '！', '？']);
            (token, token.len() + 1)
        };
        let absolute = path.len() > 1 && (path.starts_with('/') || path.get(1..3) == Some(":\\"));
        if absolute {
            found.push(start..start + len);
        }
    }
    found
}

fn byte_range(text: &str, range: Range<usize>) -> Range<usize> {
    fn byte_offset(text: &str, offset: usize) -> usize {
        let mut units = 0;
        for (index, ch) in text.char_indices() {
            if units >= offset {
                return index;
            }
            units += ch.len_utf16();
        }
        text.len()
    }
    let start = byte_offset(text, range.start);
    start..byte_offset(text, range.end.max(range.start))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnterGesture {
    pub shift: bool,
    pub control: bool,
    pub command: bool,
    pub alt: bool,
    pub composing: bool,
    pub repeat: bool,
    pub claimed_by_overlay: bool,
    pub can_submit: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnterAction {
    Pass,
    Newline,
    Consume,
    Submit { modified: bool },
}

impl EnterGesture {
    pub fn resolve(self) -> EnterAction {
        if self.alt
            || (self.control && self.command)
            || (self.shift && (self.control || self.command))
        {
            EnterAction::Pass
        } else if self.shift {
            EnterAction::Newline
        } else if self.composing {
            EnterAction::Pass
        } else if self.claimed_by_overlay || self.repeat || !self.can_submit {
            EnterAction::Consume
        } else {
            EnterAction::Submit {
                modified: self.control || self.command,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_mentions_are_reference_tokens() {
        let text = r#"see @"/tmp/My Folder/" and @/a/b.txt, not @src/x or a@/b"#;
        let tokens: Vec<_> = reference_tokens(text).into_iter().map(|r| &text[r]).collect();
        assert_eq!(tokens, [r#"@"/tmp/My Folder/""#, "@/a/b.txt"]);
    }

    #[test]
    fn the_caret_moves_over_and_deletes_a_reference_whole() {
        let mut draft = Draft::new(r#"x @"/tmp/My Folder/" y"#);
        let token = 2..20;
        draft.select_to(token.end, false);
        draft.move_caret(Motion::Left, false);
        assert_eq!(draft.caret(), token.start);
        draft.move_caret(Motion::Right, false);
        assert_eq!(draft.caret(), token.end);
        draft.select_to(token.start + 3, false);
        assert_eq!(draft.caret(), token.start);
        draft.select_to(token.end - 3, false);
        assert_eq!(draft.caret(), token.end);
        assert!(draft.delete(Motion::Left));
        assert_eq!(draft.text(), "x  y");
    }

    #[test]
    fn canonical_mentions_are_single_arrow_selection_and_delete_steps() {
        for raw in [r"@[聊天 \] \\](dsh-session:IsOpIg)", "@[插件](dsh-plugin:@org/name)"] {
            let mut draft = Draft::new(&format!("😀{raw}!"));
            let span = "😀".len().."😀".len() + raw.len();
            assert_eq!(draft.word_at(span.start), span);
            draft.select_to(span.end, false);
            draft.move_caret(Motion::Left, true);
            assert!(draft.selection_reversed());
            assert_eq!(&draft.text()[draft.selection()], raw);
            assert!(draft.delete(Motion::Right));
            assert_eq!(draft.text(), "😀!");
            assert!(draft.undo());
            draft.move_caret(Motion::Left, false);
            assert_eq!(draft.caret(), span.start);
            assert!(draft.delete(Motion::Right));
            assert_eq!(draft.text(), "😀!");
            assert!(draft.undo());
            draft.move_caret(Motion::Right, false);
            assert_eq!(draft.caret(), span.end);
            assert!(draft.delete(Motion::Left));
            assert_eq!(draft.text(), "😀!");
        }
    }

    #[test]
    fn platform_replacements_and_composition_do_not_split_a_mention() {
        let text = "😀@[chat](dsh-session:IsOpIg)!";
        let mut draft = Draft::new(text);
        assert!(draft.commit_text(Some(3..3), "?"));
        assert_eq!(draft.text(), "😀@[chat](dsh-session:IsOpIg)?!");
        assert!(draft.undo());
        assert!(draft.mark_text(Some(3..5), "界", Some(1..1)));
        assert_eq!(draft.text(), "😀界!");
        assert_eq!(draft.range_to_utf16(draft.marked().unwrap()), 2..3);
        draft.commit_text(None, "你好");
        assert_eq!(draft.text(), "😀你好!");
        assert!(draft.undo());
        assert_eq!(draft.text(), text);
    }

    #[test]
    fn malformed_or_bare_uris_remain_editable() {
        for raw in [
            "@[chat](dsh-session:IiJ)", // nonzero padding bits
            "@[chat](dsh-session:MQ)", // JSON number, not a string
            "@[chat](dsh-session:IsOpIg==)",
            "@[chat](dsh-session:%%%)",
            "@[chat](dsh-session:IsOpIg",
            "dsh-session:IsOpIg",
            "@[plugin](dsh-plugin:@org/name/extra)",
        ] {
            assert!(reference_tokens(raw).is_empty(), "{raw}");
            let mut draft = Draft::new(raw);
            assert!(draft.delete(Motion::Left));
            assert_eq!(draft.text(), &raw[..raw.len() - 1]);
        }
    }

    #[test]
    fn selection_and_undo_preserve_graphemes_and_direction() {
        let mut draft = Draft::new("one 👩‍💻\n好");
        draft.move_caret(Motion::LineStart, false);
        draft.move_caret(Motion::Left, false);
        draft.move_caret(Motion::Left, true);
        assert_eq!(&draft.text()[draft.selection()], "👩‍💻");
        assert!(draft.selection_reversed());
        assert!(draft.insert("a\r\nb"));
        assert_eq!(draft.text(), "one a\nb\n好");
        assert!(draft.undo());
        assert!(draft.selection_reversed());
        assert!(draft.redo());
        draft.move_caret(Motion::WordLeft, false);
        assert_eq!(draft.caret(), "one a\n".len());
    }

    #[test]
    fn words_and_lines_around_an_offset() {
        let draft = Draft::new("hello big  world, foo-bar\n\nend");
        let word = |offset| &draft.text()[draft.word_at(offset)];
        assert_eq!(word(1), "hello");
        assert_eq!(word(9), "  ");
        assert_eq!(word(16), ",");
        assert_eq!(word(18), "foo");
        assert_eq!(word(21), "-");
        assert_eq!(word(25), "bar");
        assert_eq!(word(26), "");
        assert_eq!(word(30), "end");
        assert_eq!(draft.line_at(3), 0..25);
        assert_eq!(draft.line_at(26), 26..26);
        assert_eq!(draft.line_at(30), 27..30);
    }

    #[test]
    fn composition_uses_relative_utf16_selection_and_one_undo_step() {
        let mut draft = Draft::new("a😀z");
        draft.select_to("a😀".len(), false);
        draft.mark_text(None, "😀好", Some(2..3));
        assert_eq!(draft.range_to_utf16(draft.selection()), 5..6);
        assert_eq!(draft.range_to_utf16(draft.marked().unwrap()), 3..6);
        draft.mark_text(None, "你", None);
        draft.commit_text(None, "你好");
        assert_eq!(draft.text(), "a😀你好z");
        assert!(!draft.is_composing());
        assert!(draft.undo());
        assert_eq!(draft.text(), "a😀z");
        assert!(!draft.undo());
    }

    #[test]
    fn composition_end_holds_enter_guard_for_oracle_window_even_when_cancelled() {
        let mut draft = Draft::new("hello");
        draft.mark_text(None, "", None);
        assert!(draft.is_composing());
        draft.finish_composition();
        assert!(!draft.is_composing());
        let ended = draft
            .composition_ended_at
            .expect("composition end recorded");
        assert!(draft.composition_guard_at(ended));
        assert!(draft.composition_guard_at(ended + std::time::Duration::from_millis(9)));
        assert!(!draft.composition_guard_at(ended + std::time::Duration::from_millis(10)));
    }

    #[test]
    fn enter_orders_modifiers_ime_overlay_and_repeat() {
        let enabled = EnterGesture {
            can_submit: true,
            ..EnterGesture::default()
        };
        assert_eq!(enabled.resolve(), EnterAction::Submit { modified: false });
        assert_eq!(
            EnterGesture {
                command: true,
                ..enabled
            }
            .resolve(),
            EnterAction::Submit { modified: true }
        );
        assert_eq!(
            EnterGesture {
                shift: true,
                composing: true,
                ..enabled
            }
            .resolve(),
            EnterAction::Newline
        );
        assert_eq!(
            EnterGesture {
                composing: true,
                ..enabled
            }
            .resolve(),
            EnterAction::Pass
        );
        assert_eq!(
            EnterGesture {
                alt: true,
                ..enabled
            }
            .resolve(),
            EnterAction::Pass
        );
        assert_eq!(
            EnterGesture {
                repeat: true,
                ..enabled
            }
            .resolve(),
            EnterAction::Consume
        );
        assert_eq!(
            EnterGesture {
                claimed_by_overlay: true,
                ..enabled
            }
            .resolve(),
            EnterAction::Consume
        );
        assert_eq!(EnterGesture::default().resolve(), EnterAction::Consume);
    }
}
