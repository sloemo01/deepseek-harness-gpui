//! Output rules shared by next-message suggestion providers.

/// Maximum number of Unicode characters in a displayed suggestion.
pub const MAX_SUGGESTION_CHARS: usize = 260;

/// Read the first nonempty line, preserving its wording and keeping only whole
/// sentences if it is over the limit. An assistant offer is not a suggestion.
pub fn clean(output: &str) -> String {
    let line = output
        .split(['\r', '\n', '\u{2028}', '\u{2029}'])
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .trim_start_matches("> ")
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

/// Give a suggestion the capitals of the person's newest message, and leave out
/// a full stop or question mark at its end when they type without.
/// `typed` holds what they typed, newest last. A message with fewer than four
/// letters says nothing about either, so the one before it counts.
pub fn as_typed(suggestion: &str, typed: &[String]) -> String {
    let cased = |line: &&String| line.chars().filter(|c| c.is_uppercase() || c.is_lowercase()).count() >= 4;
    let Some(last) = typed.iter().rev().find(cased) else {
        return suggestion.to_owned();
    };
    let upper = last.chars().filter(|c| c.is_uppercase()).count();
    let lower = last.chars().filter(|c| c.is_lowercase()).count();
    let mut line = if upper >= lower * 4 {
        suggestion.split(' ').map(shouted).collect::<Vec<_>>().join(" ")
    } else if upper == 0 {
        small_starts(suggestion)
    } else {
        suggestion.to_owned()
    };
    let stops = typed.iter().any(|line| line.trim_end().ends_with('.') || line.contains(". "));
    if !stops && line.ends_with('.') && !line.ends_with("..") {
        line.pop();
    }
    let marks = typed.iter().any(|line| line.contains(['?', '？']));
    if !marks && typed.iter().any(|line| asks(line)) && line.ends_with(['?', '？']) {
        line.pop();
    }
    line
}

/// Whether an English line is a question by its first word, with or without a
/// mark. Other languages keep the mark the model writes.
fn asks(line: &str) -> bool {
    let word = line.split(|c: char| !c.is_alphabetic()).find(|word| !word.is_empty()).unwrap_or("");
    [
        "who", "what", "whats", "why", "how", "when", "where", "which", "whose", "is", "are", "am", "was", "were",
        "do", "does", "did", "can", "could", "would", "should", "will", "has", "have",
    ]
    .contains(&word.to_lowercase().as_str())
}

/// A word in capitals. Names a computer reads, such as `src/main.rs`, stay.
fn shouted(word: &str) -> String {
    let inner = word.trim_matches(|c: char| c.is_ascii_punctuation() && !matches!(c, '/' | '_' | '~' | '@' | '`'));
    if inner.contains(['/', '\\', '_', '.', '`', '@', '~']) {
        word.to_owned()
    } else {
        // "ß" would become two letters and could pass the limit.
        word.chars().map(|c| { let mut up = c.to_uppercase(); if up.len() == 1 { up.next().unwrap_or(c) } else { c } }).collect()
    }
}

/// The line without a capital at the start of a sentence; "I", "I'm" and "PDF"
/// keep theirs.
fn small_starts(line: &str) -> String {
    let mut chars = line.chars().peekable();
    let (mut text, mut starts, mut ended) = (String::new(), true, false);
    while let Some(c) = chars.next() {
        if starts && c.is_uppercase() && chars.peek().is_some_and(|next| next.is_lowercase()) {
            text.extend(c.to_lowercase());
        } else {
            text.push(c);
        }
        starts = c.is_whitespace() && (ended || starts);
        ended = matches!(c, '.' | '?' | '!' | '…');
    }
    text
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
        assert_eq!(clean("> \"use this one\""), "use this one");
        assert_eq!(clean("could you do that\rsecond line"), "could you do that");
    }

    #[test]
    fn a_suggestion_takes_the_capitals_and_ending_of_the_newest_message() {
        let like = |line: &str, typed: &[&str]| {
            as_typed(line, &typed.iter().map(|line| line.to_string()).collect::<Vec<_>>())
        };
        let loud = ["can you look at this", "WHY IS THE TEST RED"];
        assert_eq!(like("fix it and run it again.", &loud), "FIX IT AND RUN IT AGAIN");
        assert_eq!(like("open src/main.rs, then README.md.", &loud), "OPEN src/main.rs, THEN README.md");
        assert_eq!(like("und die straße", &loud), "UND DIE STRAßE");
        let quiet = ["WHY IS THE TEST RED", "ah ok, that one"];
        assert_eq!(like("Fix it. Then run Cargo again.", &quiet), "fix it. then run Cargo again");
        assert_eq!(like("I want the short one", &quiet), "I want the short one");
        assert_eq!(like("PDF as well? I think so", &quiet), "PDF as well? I think so");
        assert_eq!(like("wait...", &quiet), "wait...");
        let tidy = ["Please check the other file as well."];
        assert_eq!(like("Now the tests, please.", &tidy), "Now the tests, please.");
        assert_eq!(like("What about Windows?", &loud), "WHAT ABOUT WINDOWS");
        assert_eq!(like("What about Windows?", &["does it work", "yes do it"]), "what about Windows");
        assert_eq!(like("What about Windows?", &["does it work?", "why not"]), "what about Windows?");
        assert_eq!(like("What about Windows?", &["fix the test"]), "what about Windows?");
        assert_eq!(like("¿Y en Windows?", &["arregla la prueba"]), "¿Y en Windows?");
        // Too short, or without capitals at all, to say anything.
        assert_eq!(like("Go on.", &["please try again", "OK"]), "go on");
        assert_eq!(like("Go on.", &["OK"]), "Go on.");
        assert_eq!(like("再试一次。", &["这个也能修吗"]), "再试一次。");
        assert_eq!(like("Go on.", &[]), "Go on.");
    }
}
