//! Application names that the message box and sent messages mark, and where
//! they stand in a text. A name counts as a whole word in any letter case, and
//! not in code or a path.

use std::ops::Range;
use std::sync::Arc;

use dsh_client_ui_core::composer::draft_state::reference_chips;
use gpui::{Global, RenderImage, SharedString};

/// The names to mark, as [`sorted`] orders them.
pub struct AppNames(pub Arc<[SharedString]>);

impl Global for AppNames {}

/// The names that have room for an icon, and each icon once it is there.
pub struct AppIcons(pub Vec<(SharedString, Option<Arc<RenderImage>>)>);

impl Global for AppIcons {}

impl AppIcons {
    /// What stands before `written`: nothing, or room with the icon or without it yet.
    pub fn of(&self, written: &str) -> Option<Option<Arc<RenderImage>>> {
        self.0
            .iter()
            .find(|(name, _)| same(written, name))
            .map(|(_, icon)| icon.clone())
    }
}

/// Longest first, so that "Google Chrome" goes before "Chrome".
pub fn sorted(names: impl IntoIterator<Item = SharedString>) -> Arc<[SharedString]> {
    let mut names: Vec<_> = names
        .into_iter()
        .filter(|name| !name.trim().is_empty())
        .collect();
    names.sort_by(|a, b| {
        b.chars()
            .count()
            .cmp(&a.chars().count())
            .then_with(|| a.cmp(b))
    });
    names.dedup();
    names.into()
}

/// The byte length of the start of `text` that spells `name` in any case.
fn spelled(text: &str, name: &str) -> Option<usize> {
    let mut chars = text.char_indices();
    for wanted in name.chars() {
        let (_, found) = chars.next()?;
        if found != wanted && !found.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
    }
    Some(chars.next().map_or(text.len(), |(at, _)| at))
}

/// Whether `text` is `name` in any letter case.
pub fn same(text: &str, name: &str) -> bool {
    spelled(text, name) == Some(text.len())
}

/// Whether `c` makes its neighbor a part of a longer word. Chinese, Japanese
/// and Korean writing puts no spaces around a name.
fn joins(c: char) -> bool {
    (c.is_alphanumeric() || c == '_')
        && !matches!(c, '\u{2E80}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}' | '\u{F900}'..='\u{FAFF}')
}

/// Whether `range` of `line` is a word of its own, outside paths.
fn stands_alone(line: &str, range: &Range<usize>) -> bool {
    let (before, after) = (&line[..range.start], &line[range.end..]);
    let mut back = before.chars().rev();
    let previous = back.next();
    if previous.is_some_and(|c| joins(c) || matches!(c, '.' | '-' | '@' | '~')) {
        return false;
    }
    let mut ahead = after.chars();
    let next = ahead.next();
    if next.is_some_and(joins) || matches!(next, Some('.' | '-')) && ahead.next().is_some_and(joins)
    {
        return false;
    }
    let token_start = before.rsplit(char::is_whitespace).next().unwrap_or(before);
    let token_end = after.split(char::is_whitespace).next().unwrap_or(after);
    !token_start.contains(['/', '\\']) && !token_end.contains(['/', '\\'])
}

/// The ranges between pairs of backticks on one line, and from an unpaired one on.
fn code_spans(line: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut open = None;
    for (at, _) in line.match_indices('`') {
        match open.take() {
            Some(start) => spans.push(start..at + 1),
            None => open = Some(at),
        }
    }
    spans.extend(open.map(|start| start..line.len()));
    spans
}

/// Where `names` stand in `text`, in order and without overlaps.
pub fn find(text: &str, names: &[SharedString]) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    if names.is_empty() {
        return found;
    }
    let mut fenced = false;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let head = line.trim_start();
        if head.starts_with("```") || head.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let mut skip: Option<Vec<Range<usize>>> = None;
        let mut taken = 0;
        for (at, _) in line.char_indices() {
            if at < taken {
                continue;
            }
            let hit = names.iter().find_map(|name| {
                let range = at..at + spelled(&line[at..], name)?;
                stands_alone(line, &range).then_some(range)
            });
            let Some(range) = hit else { continue };
            // Looked for only on a line that names an application.
            let skip = skip.get_or_insert_with(|| {
                let mut skip = code_spans(line);
                skip.extend(reference_chips(line).into_iter().map(|(range, _)| range));
                skip
            });
            if skip
                .iter()
                .any(|other| other.start < range.end && range.start < other.end)
            {
                continue;
            }
            taken = range.end;
            found.push(start + range.start..start + range.end);
        }
    }
    found
}

/// [`find`] of a text that is being written: only its changed lines are read again.
#[derive(Default)]
pub struct Matcher {
    names: Option<Arc<[SharedString]>>,
    text: String,
    found: Vec<Range<usize>>,
}

impl Matcher {
    pub fn update(&mut self, text: &str, names: &Arc<[SharedString]>) -> &[Range<usize>] {
        let same_names = self
            .names
            .as_ref()
            .is_some_and(|known| Arc::ptr_eq(known, names));
        if same_names && self.text == text {
            return &self.found;
        }
        let fences = |text: &str| text.contains("```") || text.contains("~~~");
        if !same_names || fences(text) || fences(&self.text) {
            self.found = find(text, names);
        } else {
            let (old, new) = (self.text.as_bytes(), text.as_bytes());
            let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
            let limit = old.len().min(new.len()) - prefix;
            let suffix = old
                .iter()
                .rev()
                .zip(new.iter().rev())
                .take(limit)
                .take_while(|(a, b)| a == b)
                .count();
            // Widened to whole lines, which a name does not leave.
            let start = new[..prefix]
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(0, |at| at + 1);
            let tail = new.len() - suffix;
            let end = new[tail..]
                .iter()
                .position(|&b| b == b'\n')
                .map_or(new.len(), |at| tail + at + 1);
            let old_end = old.len() - (new.len() - end);
            let mut found: Vec<_> = self
                .found
                .iter()
                .filter(|range| range.end <= start)
                .cloned()
                .collect();
            found.extend(
                find(&text[start..end], names)
                    .into_iter()
                    .map(|r| r.start + start..r.end + start),
            );
            found.extend(
                self.found
                    .iter()
                    .filter(|range| range.start >= old_end)
                    .map(|r| r.start - old_end + end..r.end - old_end + end),
            );
            self.found = found;
        }
        self.names = Some(names.clone());
        self.text.clear();
        self.text.push_str(text);
        &self.found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Arc<[SharedString]> {
        sorted(["Chrome", "Google Chrome", "Spotify"].map(SharedString::from))
    }

    fn marked(text: &str) -> Vec<&str> {
        find(text, &names())
            .into_iter()
            .map(|range| &text[range])
            .collect()
    }

    #[test]
    fn whole_words_in_any_case_are_found_and_the_longest_name_wins() {
        assert_eq!(
            marked("use computer use SPOTIFY, then google chrome."),
            ["SPOTIFY", "google chrome"]
        );
        assert_eq!(
            marked("Chrome and Google Chrome"),
            ["Chrome", "Google Chrome"]
        );
        assert_eq!(marked("Spotify"), ["Spotify"]);
        assert_eq!(marked("İİ spotify 用Spotify播放"), ["spotify", "Spotify"]);
    }

    #[test]
    fn longer_words_code_and_paths_stay_plain() {
        for text in [
            "Spotifyer",
            "mySpotify",
            "spotify_client",
            "google-chrome",
            "Spotify.app",
            "spotify.com",
            "/Applications/Spotify",
            "/Applications/Google Chrome.app",
            "C:\\Spotify",
            "https://open.spotify.com/x",
            "`Spotify`",
            "run `open -a Spotify",
            "```\nSpotify\n```",
            "@\"/a b/Spotify\"",
        ] {
            assert!(marked(text).is_empty(), "{text}: {:?}", marked(text));
        }
    }

    #[test]
    fn writing_step_by_step_finds_what_reading_it_all_finds() {
        let names = names();
        let mut matcher = Matcher::default();
        for text in [
            "Spotify",
            "Spotify\nchrome",
            "Spotify\nand chrome\nGoogle Chrome",
            "Spotifyx\nand chrome\nGoogle Chrome",
            "x\nSpotifyx\nand chrome\nGoogle Chrome",
            "Spotify\nand chrome\nGoogle Chrome",
            "Spotify\n```\nand chrome\nGoogle Chrome",
            "Spotify\n\nand chrome\nGoogle Chrome",
            "Spotify\nGoogle Chrome",
            "Spotify\nSpotify\nGoogle Chrome",
            "",
            "é Spotify é",
        ] {
            assert_eq!(matcher.update(text, &names), find(text, &names), "{text:?}");
        }
    }
}
