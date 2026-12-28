//! Spoken-length estimate and segmentation of read-aloud text (oracle
//! `dsh-read-aloud/src/segments.ts`, 0.3.0-rc.3). Each segment is synthesized
//! by one request, so a reading that stops early never submits the segments
//! after it. Offsets and limits count UTF-16 code units, as the oracle's
//! `String` indices do, because the Client sends them back verbatim.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

/// Marks that end a sentence; a line break counts as one.
const STRONG_MARKS: &str = "。！？；.!?;\n";
/// Marks that end a clause.
const WEAK_MARKS: &str = "，,";
/// Longest run, in UTF-16 code units, kept as one unit when it holds no pausing mark.
const UNIT_CAP: usize = 100;

static READABLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]").expect("readable pattern"));
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{N}").expect("number pattern"));

/// A half-open range of UTF-16 code units in the read-aloud text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct TextRange {
    pub start: usize,
    pub end: usize,
}

/// How long segments are and how much text one request may carry.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SegmentRule {
    /// Estimated spoken length, in milliseconds, at which a segment closes at the next sentence end.
    pub target_ms: f64,
    /// Longest segment in UTF-16 code units.
    pub max_characters: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tail {
    Strong,
    Weak,
    Hard,
}

struct Unit {
    range: TextRange,
    ms: f64,
    tail: Tail,
    readable: bool,
}

/// Text as UTF-16 code units, with each code point's start offset.
struct Utf16 {
    units: Vec<u16>,
    /// `(offset, char)` for every code point, in order.
    chars: Vec<(usize, char)>,
}

impl Utf16 {
    fn new(text: &str) -> Self {
        let mut units = Vec::with_capacity(text.len());
        let mut chars = Vec::with_capacity(text.len());
        for char in text.chars() {
            chars.push((units.len(), char));
            let mut buffer = [0u16; 2];
            units.extend_from_slice(char.encode_utf16(&mut buffer));
        }
        Self { units, chars }
    }

    fn slice(&self, range: TextRange) -> String {
        String::from_utf16_lossy(&self.units[range.start..range.end])
    }
}

fn readable(char: char) -> bool {
    let mut buffer = [0u8; 4];
    READABLE.is_match(char.encode_utf8(&mut buffer))
}

fn number(char: char) -> bool {
    let mut buffer = [0u8; 4];
    NUMBER.is_match(char.encode_utf8(&mut buffer))
}

/// Ideographs, kana, Hangul syllables, and the CJK blocks around them: one such character is one spoken syllable.
fn ideographic(char: char) -> bool {
    matches!(char, '\u{2E80}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}')
}

/// A mark pauses unless it is an ASCII mark directly followed by an ASCII letter or digit, as in `3.14` or `a,b`.
fn pauses(mark: char, next: Option<char>) -> bool {
    if !STRONG_MARKS.contains(mark) && !WEAK_MARKS.contains(mark) {
        return false;
    }
    mark == '\n' || (mark as u32) > 0x7F || !next.is_some_and(|next| next.is_ascii_alphanumeric())
}

fn weight(char: char, next: Option<char>) -> f64 {
    if readable(char) {
        return if ideographic(char) || number(char) { 200.0 } else { 70.0 };
    }
    if char == '、' || char == '：' {
        return 150.0;
    }
    if !pauses(char, next) {
        return 0.0;
    }
    if STRONG_MARKS.contains(char) { 300.0 } else { 150.0 }
}

/// Estimate how long a voice takes to read a text: 200 ms for an ideograph,
/// kana, Hangul syllable or digit, 70 ms for any other letter, 300 ms for a
/// sentence end, and 150 ms for a clause mark.
pub(crate) fn speech_estimate_ms(text: &str) -> f64 {
    let chars: Vec<char> = text.chars().collect();
    chars.iter().enumerate().map(|(index, char)| weight(*char, chars.get(index + 1).copied())).sum()
}

/// Ranges that each end right after a pausing mark, or at the end of the text.
fn clauses(text: &Utf16) -> Vec<TextRange> {
    let mut out = Vec::new();
    let mut start = 0;
    for (index, (offset, char)) in text.chars.iter().enumerate() {
        let end = offset + char.len_utf16();
        if !pauses(*char, text.chars.get(index + 1).map(|(_, next)| *next)) {
            continue;
        }
        out.push(TextRange { start, end });
        start = end;
    }
    if start < text.units.len() {
        out.push(TextRange { start, end: text.units.len() });
    }
    out
}

/// Cut a clause longer than `cap` after its last space inside each window, or at the window end when it has none.
fn capped(text: &Utf16, clause: TextRange, cap: usize) -> Vec<TextRange> {
    let mut out = Vec::new();
    let mut start = clause.start;
    while clause.end - start > cap {
        let mut end = start + cap;
        // `text.lastIndexOf(' ', end - 1)`.
        let space = text.units[..end].iter().rposition(|unit| *unit == u16::from(b' '));
        if let Some(space) = space.filter(|space| *space > start) {
            end = space + 1;
        } else if end - 1 > start && text.units.get(end).is_some_and(|unit| unit & 0xFC00 == 0xDC00) {
            // A cut between the halves of a surrogate pair moves before the pair.
            end -= 1;
        }
        out.push(TextRange { start, end });
        start = end;
    }
    out.push(TextRange { start, end: clause.end });
    out
}

fn unit(text: &Utf16, range: TextRange) -> Unit {
    let slice = text.slice(range);
    // `slice.slice(-1)`: the last UTF-16 code unit.
    let last = text.units[range.end - 1];
    let last = char::from_u32(u32::from(last));
    let tail = match last {
        Some(last) if STRONG_MARKS.contains(last) => Tail::Strong,
        Some(last) if WEAK_MARKS.contains(last) || last == ' ' => Tail::Weak,
        _ => Tail::Hard,
    };
    Unit { range, ms: speech_estimate_ms(&slice), tail, readable: slice.chars().any(readable) }
}

/// Split read-aloud text into the segments that are synthesized one request
/// each. A segment closes at a sentence end once its estimate reaches the
/// target, at a clause mark or space from 1.5 times the target, and anywhere
/// from twice the target. A remainder estimated at half the target or less
/// stays in the segment before it. Every segment starts at a letter or digit's
/// unit and holds at most `max_characters` code units; text without a letter
/// or digit before, between or after segments is in no segment.
///
/// Returns ranges in reading order; empty when the text holds no letter or digit.
pub(crate) fn segment_speech(text: &str, rule: SegmentRule) -> Vec<TextRange> {
    let text = Utf16::new(text);
    let cap = UNIT_CAP.min(rule.max_characters);
    let units: Vec<Unit> = clauses(&text)
        .into_iter()
        .flat_map(|clause| capped(&text, clause, cap))
        .map(|range| unit(&text, range))
        .collect();
    let total: f64 = units.iter().map(|piece| piece.ms).sum();
    // readable_after[i]: whether a unit after i holds a letter or digit.
    let mut later = false;
    let mut readable_after = vec![false; units.len()];
    for (index, piece) in units.iter().enumerate().rev() {
        readable_after[index] = later;
        later |= piece.readable;
    }
    let mut segments = Vec::new();
    let (mut start, mut end, mut ms, mut spent, mut open) = (0usize, 0usize, 0.0f64, 0.0f64, false);
    for (index, piece) in units.iter().enumerate() {
        spent += piece.ms;
        if !open && !piece.readable {
            start = piece.range.end;
            continue;
        }
        open = true;
        ms += piece.ms;
        if piece.readable {
            end = piece.range.end;
        }
        // The last segment ends at the last readable unit, so a segment closes only while readable text follows it.
        let Some(next) = units.get(index + 1) else { continue };
        if !readable_after[index] {
            continue;
        }
        let full = next.range.end - start > rule.max_characters;
        let factor = match piece.tail {
            Tail::Strong => 0.0,
            Tail::Weak => 1.5,
            Tail::Hard => 2.0,
        };
        let due = ms >= rule.target_ms
            && total - spent > rule.target_ms / 2.0
            && (piece.tail == Tail::Strong || ms >= rule.target_ms * factor);
        if !full && !due {
            continue;
        }
        segments.push(TextRange { start, end: piece.range.end });
        start = piece.range.end;
        ms = 0.0;
        open = false;
    }
    if open {
        segments.push(TextRange { start, end });
    }
    segments
}
