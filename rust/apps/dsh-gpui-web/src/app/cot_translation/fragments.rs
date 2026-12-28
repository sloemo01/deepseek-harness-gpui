//! Port of `packages/experimental/client-ui-cot-translation/src/client/translation.ts`
//! fragmenting: split reasoning into completed paragraphs and request-sized
//! fragments, preserving the exact source whitespace.
//!
//! The oracle works on JavaScript strings, so every length and cut here is in
//! UTF-16 code units: `maxTextChars` is the translator's UTF-16 request limit
//! and a cut may never split a surrogate pair. The separator matches
//! `/\r?\n(?:[\t ]*\r?\n)+/g` (a paragraph break).

/// One source fragment and its untranslated separator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Fragment {
    /// Source text submitted for translation.
    pub text: String,
    /// Whitespace (or paragraph separator) kept verbatim after the text.
    pub suffix: String,
    /// Whether the fragment may be submitted (its paragraph is finished).
    pub complete: bool,
}

/// JavaScript `\s` for one UTF-16 code unit.
fn is_js_whitespace(unit: u16) -> bool {
    matches!(
        unit,
        0x0009..=0x000d
            | 0x0020
            | 0x00a0
            | 0x1680
            | 0x2000..=0x200a
            | 0x2028
            | 0x2029
            | 0x202f
            | 0x205f
            | 0x3000
            | 0xfeff
    )
}

/// Start of the last whitespace run, i.e. the index `s.search(/\s+\S*$/)`
/// returns: the oracle cuts there so a word is never split and the trailing
/// whitespace travels in the next fragment's suffix.
fn last_whitespace_run(units: &[u16]) -> Option<usize> {
    let mut run: Option<usize> = None;
    let mut inside = false;
    for (index, unit) in units.iter().enumerate() {
        if is_js_whitespace(*unit) {
            if !inside {
                run = Some(index);
                inside = true;
            }
        } else {
            inside = false;
        }
    }
    run
}

/// Whether `unit` is a UTF-16 high surrogate, as `charAt` would report.
fn is_high_surrogate(unit: u16) -> bool {
    (0xd800..=0xdbff).contains(&unit)
}

/// Paragraph separators as the oracle's global regex finds them: `\r?\n`
/// followed by one or more `[\t ]*\r?\n` groups.
fn separators(units: &[u16]) -> Vec<(usize, usize)> {
    const CR: u16 = b'\r' as u16;
    const LF: u16 = b'\n' as u16;
    let mut found = Vec::new();
    let mut index = 0;
    while index < units.len() {
        let start = index;
        let mut cursor = index;
        if units[cursor] == CR && units.get(cursor + 1) == Some(&LF) {
            cursor += 2;
        } else if units[cursor] == LF {
            cursor += 1;
        } else {
            index += 1;
            continue;
        }
        let mut extended = 0;
        loop {
            let mut next = cursor;
            while next < units.len() && (units[next] == b'\t' as u16 || units[next] == b' ' as u16) {
                next += 1;
            }
            if units.get(next) == Some(&LF) {
                cursor = next + 1;
                extended += 1;
            } else if units.get(next) == Some(&CR) && units.get(next + 1) == Some(&LF) {
                cursor = next + 2;
                extended += 1;
            } else {
                break;
            }
        }
        if extended == 0 {
            index += 1;
        } else {
            found.push((start, cursor));
            index = cursor;
        }
    }
    found
}

/// Split reasoning into completed paragraphs and request-sized fragments.
///
/// # Arguments
/// * `text` - original reasoning, including its exact whitespace.
/// * `running` - whether the final paragraph may still grow.
/// * `max_text_chars` - translator's configured UTF-16 request limit.
pub(super) fn reasoning_fragments(text: &str, running: bool, max_text_chars: usize) -> Vec<Fragment> {
    let source: Vec<u16> = text.encode_utf16().collect();
    let separators = separators(&source);
    let mut result = Vec::new();
    let mut start = 0;
    let mut separator = 0;
    loop {
        let (end, suffix) = match separators.get(separator) {
            Some((begin, end)) => (*begin, source[*begin..*end].to_vec()),
            None => (source.len(), Vec::new()),
        };
        let mut remaining = source[start..end].to_vec();
        while remaining.len() > max_text_chars {
            let mut cut = max_text_chars;
            if cut > 0 && is_high_surrogate(remaining[cut - 1]) {
                cut -= 1;
            }
            if let Some(whitespace) = last_whitespace_run(&remaining[..cut]) {
                if whitespace > 0 {
                    cut = whitespace;
                }
            }
            let text: Vec<u16> = remaining[..cut].to_vec();
            let rest = &remaining[cut..];
            let whitespace = rest
                .iter()
                .position(|unit| !is_js_whitespace(*unit))
                .unwrap_or(rest.len());
            let suffix: Vec<u16> = rest[..whitespace].to_vec();
            remaining = rest[whitespace..].to_vec();
            result.push(Fragment {
                text: String::from_utf16_lossy(&text),
                suffix: String::from_utf16_lossy(&suffix),
                complete: true,
            });
        }
        let finished = separator < separators.len();
        result.push(Fragment {
            text: String::from_utf16_lossy(&remaining),
            suffix: String::from_utf16_lossy(&suffix),
            complete: finished || !running,
        });
        let Some((_, next)) = separators.get(separator) else {
            return result;
        };
        start = *next;
        separator += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Oracle `translation.client.spec.ts` "translates only completed content":
    /// only finished paragraphs may be submitted.
    #[test]
    fn only_completed_paragraphs_are_complete() {
        let cases: &[(&str, bool, &[bool])] = &[
            ("", true, &[false]),
            ("unfinished", true, &[false]),
            ("settled", false, &[true]),
            ("First\n\nTail", true, &[true, false]),
            ("First\r\n \r\nSecond", false, &[true, true]),
            (" \n\n", false, &[true, true]),
        ];
        for (text, running, expected) in cases {
            let fragments = reasoning_fragments(text, *running, 4000);
            let complete: Vec<bool> = fragments.iter().map(|fragment| fragment.complete).collect();
            assert_eq!(complete, *expected, "{text:?} running={running}");
        }
    }

    /// Oracle "retains exact whitespace and keeps every chunk within the
    /// configured Unicode-safe cap": every chunk is UTF-16 safe and the join is
    /// the original.
    #[test]
    fn fragments_keep_whitespace_and_stay_within_the_cap() {
        for text in [
            "abcdefgh",
            "hello world again",
            "A\u{1f600}B\u{1f600}C\u{1f600}",
            "AB\u{1f600}CD",
            "first\r\n \r\nsecond",
            "  leading   trailing  ",
        ] {
            let parts = reasoning_fragments(text, false, 3);
            let joined: String = parts
                .iter()
                .map(|part| format!("{}{}", part.text, part.suffix))
                .collect();
            assert_eq!(joined, text);
            for part in &parts {
                let length = part.text.encode_utf16().count();
                assert!(length <= 3, "{:?} is {length} units", part.text);
                let units: Vec<u16> = part.text.encode_utf16().collect();
                assert!(
                    units.last().is_none_or(|unit| !is_high_surrogate(*unit)),
                    "{:?} ends on a high surrogate",
                    part.text
                );
                assert!(
                    units.first().is_none_or(|unit| !(0xdc00..=0xdfff).contains(unit)),
                    "{:?} starts on a low surrogate",
                    part.text
                );
            }
        }
    }

    /// Oracle "finishes long streaming chunks while retaining the incomplete
    /// tail": with a four-unit cap, `abcdefghij` is `abcd`, `efgh`, `ij`.
    #[test]
    fn long_text_is_chunked_and_the_tail_waits() {
        let parts = reasoning_fragments("abcdefghij", true, 4);
        let texts: Vec<&str> = parts.iter().map(|part| part.text.as_str()).collect();
        assert_eq!(texts, ["abcd", "efgh", "ij"]);
        let complete: Vec<bool> = parts.iter().map(|part| part.complete).collect();
        assert_eq!(complete, [true, true, false]);
        let settled = reasoning_fragments("abcdefghij", false, 4);
        assert!(settled.iter().all(|part| part.complete));
    }

    /// A cut inside a word backs up to the last whitespace run and keeps it in
    /// the suffix, exactly as `search(/\s+\S*$/)` does.
    #[test]
    fn cuts_back_up_to_the_last_whitespace_run() {
        let parts = reasoning_fragments("hello world again", false, 8);
        let texts: Vec<&str> = parts.iter().map(|part| part.text.as_str()).collect();
        assert_eq!(texts, ["hello", "world", "again"]);
        assert_eq!(parts[0].suffix, " ");
        assert_eq!(parts[1].suffix, " ");
        let joined: String = parts
            .iter()
            .map(|part| format!("{}{}", part.text, part.suffix))
            .collect();
        assert_eq!(joined, "hello world again");
    }
}
