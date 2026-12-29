//! Output rules shared by next-message suggestion providers.

/// Maximum number of Unicode characters in a displayed suggestion.
pub const MAX_SUGGESTION_CHARS: usize = 250;

/// Read the first nonempty line, preserving its wording and keeping only whole
/// sentences if it is over the limit. An assistant offer is not a suggestion.
pub fn clean(output: &str) -> String {
    let line = output
        .split(['\r', '\n', '\u{2028}', '\u{2029}'])
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .trim_matches(|c| matches!(c, '"' | '\'' | '`' | '“' | '”'))
        .trim();
    let line = whole_sentences(line);
    let start = line
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
        .replace('’', "'");
    let assistant = [
        "would you like",
        "do you want me to",
        "shall i",
        "should i",
        "i can ",
        "i'll ",
        "i will ",
        "let me ",
        "here is",
        "here's",
        "sure,",
    ]
    .iter()
    .any(|&prefix| start.starts_with(prefix));
    if assistant {
        String::new()
    } else {
        line.to_owned()
    }
}

fn whole_sentences(line: &str) -> &str {
    let mut through = 0;
    for (count, (at, ch)) in line.char_indices().enumerate() {
        if count == MAX_SUGGESTION_CHARS {
            return &line[..through];
        }
        let end = at + ch.len_utf8();
        if matches!(ch, '。' | '？' | '！')
            || (matches!(ch, '.' | '?' | '!' | '…') && line[end..].starts_with(' '))
        {
            through = end;
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestion_sentence_ends_cover_both_punctuation_styles() {
        let long = "x".repeat(MAX_SUGGESTION_CHARS);
        for end in ['.', '?', '!', '…', '。', '？', '！'] {
            let sentence = format!("check this{end}");
            let separator = if matches!(end, '。' | '？' | '！') {
                ""
            } else {
                " "
            };
            assert_eq!(clean(&format!("{sentence}{separator}{long}")), sentence);
        }
        assert_eq!(clean("use  this one?"), "use  this one?");
        assert_eq!(clean("could you do that\rsecond line"), "could you do that");
    }
}
