//! Multilingual fuzzy search used by session and workspace pickers.
//!
//! This is the Rust counterpart of `dsh-util-text-search`: every whitespace
//! term must match one key, fuzzy keys rank prefix/substring/word-start
//! subsequences ahead of opaque substring keys, and equal ranks retain product
//! order. Normalization is case-, width-, and combining-diacritic-insensitive.
//! Subsequence scoring mechanically ports the oracle's `fuzzysort.single` path
//! for single whitespace-free terms rather than substituting a local ranking.

use unicode_normalization::UnicodeNormalization;

pub const FUZZY_PREFIX: f64 = 4.0;
pub const FUZZY_SUBSTRING: f64 = 3.0;
pub const FUZZY_SUBSEQUENCE: f64 = 2.0;
pub const SUBSTRING: f64 = 1.0;

#[derive(Clone, Debug, Default)]
pub struct SearchKeys {
    pub fuzzy: Vec<String>,
    pub substring: Vec<String>,
}

fn stroked(c: char) -> char {
    match c {
        'ø' => 'o',
        'Ø' => 'O',
        'ł' => 'l',
        'Ł' => 'L',
        'đ' => 'd',
        'Đ' => 'D',
        'ð' => 'd',
        'Ð' => 'D',
        'ı' => 'i',
        'ħ' => 'h',
        'Ħ' => 'H',
        'ŧ' => 't',
        'Ŧ' => 'T',
        other => other,
    }
}

/// Width- and diacritic-insensitive form that preserves case for camel humps.
pub fn strip(value: &str) -> String {
    if value.bytes().all(|byte| (0x20..=0x7e).contains(&byte)) {
        return value.to_owned();
    }
    value
        .nfkd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .collect::<String>()
        .nfkc()
        .map(stroked)
        .collect()
}

pub fn fold(value: &str) -> String {
    strip(value).to_lowercase()
}

fn utf16(value: &str) -> Vec<u16> {
    value.encode_utf16().collect()
}

fn code_point_at(units: &[u16], index: usize) -> Option<char> {
    let unit = *units.get(index)? as u32;
    if (0xd800..=0xdbff).contains(&unit)
        && let Some(low) = units.get(index + 1).copied().map(u32::from)
        && (0xdc00..=0xdfff).contains(&low)
    {
        let scalar = 0x10000 + ((unit - 0xd800) << 10) + (low - 0xdc00);
        return char::from_u32(scalar);
    }
    char::from_u32(unit)
}

fn code_point_before(units: &[u16], index: usize) -> Option<char> {
    if index == 0 {
        return None;
    }
    let unit = *units.get(index - 1)? as u32;
    if (0xdc00..=0xdfff).contains(&unit)
        && index >= 2
        && let Some(high) = units.get(index - 2).copied().map(u32::from)
        && (0xd800..=0xdbff).contains(&high)
    {
        let scalar = 0x10000 + ((high - 0xd800) << 10) + (unit - 0xdc00);
        return char::from_u32(scalar);
    }
    char::from_u32(unit)
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
}

fn unspaced(c: char) -> bool {
    matches!(
        c,
        '\u{4e00}'..='\u{9fff}'
            | '\u{3400}'..='\u{4dbf}'
            | '\u{20000}'..='\u{2a6df}'
            | '\u{2a700}'..='\u{2b73f}'
            | '\u{2b740}'..='\u{2b81f}'
            | '\u{2b820}'..='\u{2ceaf}'
            | '\u{f900}'..='\u{faff}'
            | '\u{2f800}'..='\u{2fa1f}'
            | '\u{3040}'..='\u{309f}'
            | '\u{30a0}'..='\u{30ff}'
            | '\u{31f0}'..='\u{31ff}'
            | '\u{ff66}'..='\u{ff9d}'
            | '\u{ac00}'..='\u{d7af}'
            | '\u{1100}'..='\u{11ff}'
            | '\u{3130}'..='\u{318f}'
            | '\u{a960}'..='\u{a97f}'
            | '\u{d7b0}'..='\u{d7ff}'
    )
}

/// Whether `units[index]` starts a word in the same sense as the Web search:
/// after a separator, at a lower-to-upper camel hump, or every character in
/// scripts written without spaces. Indexes are UTF-16 offsets, as in the oracle.
fn word_start_units(units: &[u16], index: usize) -> bool {
    if index == 0 {
        return true;
    }
    let Some(char) = code_point_at(units, index) else {
        return false;
    };
    let Some(previous) = code_point_before(units, index) else {
        return false;
    };
    !is_word_char(previous) || unspaced(char) || (char.is_uppercase() && previous.is_lowercase())
}

/// Whether `text[index]` starts a word. This string-facing convenience is kept
/// for migration callers; fuzzysort internals use UTF-16 positions directly.
pub fn word_start(text: &str, index: usize) -> bool {
    word_start_units(&utf16(text), index)
}

fn scan_beginnings(target_units: &[u16]) -> Vec<usize> {
    let mut beginnings = Vec::new();
    let mut was_upper = false;
    let mut was_alnum = false;
    for (index, code) in target_units.iter().copied().enumerate() {
        let upper = (65..=90).contains(&code);
        let alnum = upper || (97..=122).contains(&code) || (48..=57).contains(&code);
        let beginning = (upper && !was_upper) || !was_alnum || !alnum;
        was_upper = upper;
        was_alnum = alnum;
        if beginning {
            beginnings.push(index);
        }
    }
    beginnings
}

fn make_next_beginnings(target_units: &[u16], beginnings: &[usize]) -> Vec<usize> {
    let target_len = target_units.len();
    let mut next = vec![target_len; target_len];
    let mut fill = 0;
    for beginning in beginnings {
        while fill < *beginning {
            next[fill] = *beginning;
            fill += 1;
        }
    }
    while fill < target_len {
        next[fill] = target_len;
        fill += 1;
    }
    next
}

fn find_units(haystack: &[u16], needle: &[u16], from: usize) -> Option<usize> {
    if needle.is_empty() {
        return Some(from.min(haystack.len()));
    }
    if from >= haystack.len() || needle.len() > haystack.len().saturating_sub(from) {
        return None;
    }
    (from..=haystack.len() - needle.len())
        .find(|start| haystack[*start..*start + needle.len()] == *needle)
}

fn contiguous_at(haystack: &[u16], needle: &[u16], start: usize) -> bool {
    haystack.len() >= start + needle.len() && haystack[start..start + needle.len()] == *needle
}

fn lower_bound(values: &[usize], mut start: usize, mut end: usize, value: usize) -> usize {
    while start < end {
        let middle = usize::midpoint(start, end);
        if values[middle] < value {
            start = middle + 1;
        } else {
            end = middle;
        }
    }
    start
}

fn normalize_score(value: f64) -> f64 {
    if value == f64::NEG_INFINITY {
        0.0
    } else if value > 1.0 {
        value
    } else {
        std::f64::consts::E.powf(((-value + 1.0).powf(0.04307) - 1.0) * -2.0)
    }
}

struct FuzzyTarget {
    lower_units: Vec<u16>,
    beginnings: Vec<usize>,
    next_beginnings: Vec<usize>,
}

impl FuzzyTarget {
    fn new(original_units: Vec<u16>) -> Self {
        let original = String::from_utf16_lossy(&original_units);
        let lower_units = utf16(&original.to_lowercase());
        let beginnings = scan_beginnings(&original_units);
        let next_beginnings = make_next_beginnings(&original_units, &beginnings);
        Self {
            lower_units,
            beginnings,
            next_beginnings,
        }
    }
}

struct FuzzyHit {
    score: f64,
    first_index: usize,
}

fn calculate_score(
    matches: &[usize],
    search_len: usize,
    target_len: usize,
    strict: bool,
    beginning_len: usize,
    substring: bool,
    substring_start: bool,
    substring_end: bool,
) -> f64 {
    let mut score = 0.0;
    let mut groups = 0.0;
    for index in 1..search_len {
        if matches[index] - matches[index - 1] != 1 {
            score -= matches[index] as f64;
            groups += 1.0;
        }
    }
    let unmatched_distance = matches[search_len - 1] - matches[0] - (search_len - 1);
    score -= (12.0 + unmatched_distance as f64) * groups;
    if matches[0] != 0 {
        score -= matches[0] as f64 * matches[0] as f64 * 0.2;
    }
    if !strict {
        score *= 1000.0;
    } else if beginning_len > 24 {
        score *= (beginning_len - 24) as f64 * 10.0;
    }

    let length_penalty = (target_len - search_len) as f64 / 2.0;
    score -= length_penalty;
    let substring_bonus = 1.0 + (search_len * search_len) as f64;
    if substring {
        score /= substring_bonus;
    }
    if substring_start {
        score /= substring_bonus;
    }
    score -= length_penalty;
    if substring_end {
        score + 4.0_f64.min(-score / 2.0)
    } else {
        score
    }
}

fn algorithm2(search_codes: &[u16], target: &FuzzyTarget) -> Option<FuzzyHit> {
    let target_codes = &target.lower_units;
    let target_len = target_codes.len();
    let first_code = search_codes[0];
    let second_code = search_codes[1];

    let mut first = 0usize;
    while target_codes.get(first).copied() != Some(first_code) {
        first += 1;
        if first >= target_len {
            return None;
        }
    }
    let mut second = first + 1;
    while target_codes.get(second).copied() != Some(second_code) {
        second += 1;
        if second >= target_len {
            return None;
        }
    }

    let beginnings = &target.beginnings;
    let start = 0usize;
    let end = beginnings.len();
    let substring_index = find_units(target_codes, search_codes, first);
    let mut low = substring_index
        .map(|index| lower_bound(beginnings, start, end, index))
        .unwrap_or(start);
    let mut substring_start =
        substring_index.is_some_and(|index| low < end && beginnings[low] == index);
    let mut strict = substring_start && substring_index == Some(first);

    if !strict {
        let mut first_beginning = start;
        while first_beginning < end && beginnings[first_beginning] < first {
            first_beginning += 1;
        }

        let mut backtracks = 0;
        while first_beginning < end {
            let strict_first = beginnings[first_beginning];
            if target_codes.get(strict_first).copied() != Some(first_code) {
                first_beginning += 1;
                continue;
            }

            let consecutive = strict_first + 1;
            if target_codes.get(consecutive).copied() == Some(second_code) {
                first = strict_first;
                second = consecutive;
                strict = true;
                break;
            }

            let mut second_beginning = first_beginning + 1;
            while second_beginning < end && beginnings[second_beginning] <= consecutive {
                second_beginning += 1;
            }
            while second_beginning < end
                && target_codes.get(beginnings[second_beginning]).copied() != Some(second_code)
            {
                second_beginning += 1;
            }
            if second_beginning < end {
                first = strict_first;
                second = beginnings[second_beginning];
                strict = true;
                break;
            }

            backtracks += 1;
            if backtracks > 200 {
                break;
            }
            first_beginning += 1;
        }
    }

    if let Some(mut index) = substring_index {
        if !substring_start {
            while low < end && beginnings[low] <= index {
                low += 1;
            }
            while low < end {
                let candidate = beginnings[low];
                if target_codes.get(candidate).copied() == Some(first_code)
                    && target_codes.get(candidate + 1).copied() == Some(second_code)
                {
                    index = candidate;
                    substring_start = true;
                    break;
                }
                low += 1;
            }
        }
        if !strict || substring_start {
            first = index;
            second = index + 1;
        }
    }

    let substring = substring_index.is_some();
    let mut result_score = if second - first == 1 {
        0.0
    } else {
        first as f64 - second as f64 * 2.0 - 11.0
    };
    if first != 0 {
        result_score -= first as f64 * first as f64 * 0.2;
    }
    if !strict {
        result_score *= 1000.0;
    } else if end - start > 24 {
        result_score *= (end - start - 24) as f64 * 10.0;
    }

    let length_penalty = (target_len - 2) as f64 / 2.0;
    result_score -= length_penalty;
    if substring {
        result_score /= 5.0;
    }
    if substring_start {
        result_score /= 5.0;
    }
    result_score -= length_penalty;
    let substring_end = substring
        && second == first + 1
        && (second + 1 == target_len
            || lower_bound(beginnings, start, end, second + 1) < end
                && beginnings[lower_bound(beginnings, start, end, second + 1)] == second + 1);
    let denormalized = if substring_end {
        result_score + 4.0_f64.min(-result_score / 2.0)
    } else {
        result_score
    };
    Some(FuzzyHit {
        score: normalize_score(denormalized),
        first_index: first,
    })
}

fn algorithm(search_codes: &[u16], target: &FuzzyTarget) -> Option<FuzzyHit> {
    let target_codes = &target.lower_units;
    let search_len = search_codes.len();
    let target_len = target_codes.len();
    let mut simple_match = vec![0usize; search_len];
    let mut search_index = 0usize;
    let mut target_index = 0usize;
    let mut search_code = search_codes[0];
    loop {
        if target_codes.get(target_index).copied() == Some(search_code) {
            simple_match[search_index] = target_index;
            search_index += 1;
            if search_index == search_len {
                break;
            }
            search_code = search_codes[search_index];
        }
        target_index += 1;
        if target_index >= target_len {
            return None;
        }
    }

    if search_len == 1 {
        let mut match_index = simple_match[0];
        let mut strict = false;
        for beginning in &target.beginnings {
            if target_codes.get(*beginning).copied() == Some(search_code) {
                match_index = *beginning;
                strict = true;
                break;
            }
        }
        let mut result_score = if match_index == 0 {
            0.0
        } else {
            -(match_index as f64) * match_index as f64 * 0.2
        };
        if !strict {
            result_score *= 1000.0;
        } else if target.beginnings.len() > 24 {
            result_score *= (target.beginnings.len() - 24) as f64 * 10.0;
        }
        return Some(FuzzyHit {
            score: normalize_score(result_score - (target_len - 1) as f64),
            first_index: match_index,
        });
    }

    let next = &target.next_beginnings;
    let mut beginning_len = target.beginnings.len();
    if beginning_len == 0 {
        beginning_len = 1;
        let mut index = next[0];
        while index < target_len {
            beginning_len += 1;
            index = next[index];
        }
    }

    let mut substring_index = find_units(target_codes, search_codes, simple_match[0]);
    let is_substring = substring_index.is_some();
    let mut substring_start = substring_index
        .is_some_and(|index| index == 0 || next.get(index - 1).copied() == Some(index));

    let mut strict = false;
    let mut strict_match = vec![0usize; search_len];
    let mut strict_len = 0usize;
    if substring_start && substring_index == Some(simple_match[0]) {
        strict = true;
    } else {
        let mut search_index = 0usize;
        let mut target_index = if simple_match[0] == 0 {
            0
        } else {
            next.get(simple_match[0] - 1).copied().unwrap_or(target_len)
        };
        let mut backtracks = 0;
        if target_index != target_len {
            loop {
                if target_index >= target_len {
                    if search_index == 0 {
                        break;
                    }
                    backtracks += 1;
                    if backtracks > 200 {
                        break;
                    }
                    search_index -= 1;
                    if strict_len == 0 {
                        break;
                    }
                    strict_len -= 1;
                    let previous = strict_match[strict_len];
                    target_index = next.get(previous).copied().unwrap_or(target_len);
                } else if target_codes.get(target_index).copied()
                    == search_codes.get(search_index).copied()
                {
                    strict_match[strict_len] = target_index;
                    strict_len += 1;
                    search_index += 1;
                    if search_index == search_len {
                        strict = true;
                        break;
                    }
                    target_index += 1;
                } else {
                    target_index = next.get(target_index).copied().unwrap_or(target_len);
                }
            }
        }
    }

    if let Some(mut index) = substring_index {
        if !substring_start {
            let mut beginning = 0usize;
            while beginning < next.len() {
                if beginning > index {
                    if contiguous_at(target_codes, search_codes, beginning) {
                        index = beginning;
                        substring_start = true;
                        break;
                    }
                }
                let next_beginning = next[beginning];
                if next_beginning <= beginning {
                    break;
                }
                beginning = next_beginning;
            }
        }
        substring_index = Some(index);
    }

    let matches: Vec<usize> = if !strict {
        if let Some(index) = substring_index {
            (0..search_len).map(|offset| index + offset).collect()
        } else {
            simple_match.clone()
        }
    } else if substring_start {
        let index = substring_index.unwrap_or(simple_match[0]);
        (0..search_len).map(|offset| index + offset).collect()
    } else {
        strict_match[..strict_len].to_vec()
    };
    if matches.len() < search_len {
        return None;
    }

    let match_end = matches[search_len - 1] + 1;
    let substring_end = is_substring
        && match_end - matches[0] == search_len
        && (match_end == target_len || next.get(match_end - 1).copied() == Some(match_end));
    let denormalized = calculate_score(
        &matches,
        search_len,
        target_len,
        strict,
        beginning_len,
        is_substring,
        substring_start,
        substring_end,
    );
    Some(FuzzyHit {
        score: normalize_score(denormalized),
        first_index: matches[0],
    })
}

/// The oracle's `fuzzysort.single` scoring path for one whitespace-free term.
/// Targets are already tail slices beginning at candidate word starts.
fn fuzzysort_single(term_units: &[u16], target_units: &[u16]) -> Option<FuzzyHit> {
    if term_units.is_empty() || target_units.is_empty() {
        return None;
    }
    let term = String::from_utf16_lossy(term_units);
    let search_codes = utf16(&term.to_lowercase());
    let target = FuzzyTarget::new(target_units.to_vec());
    if search_codes.len() == 2 {
        algorithm2(&search_codes, &target)
    } else {
        algorithm(&search_codes, &target)
    }
}

fn in_order_units(term: &[u16], text: &[u16]) -> bool {
    let mut at = 0;
    for code in term {
        let Some(pos) = text
            .get(at..)
            .and_then(|tail| tail.iter().position(|candidate| candidate == code))
        else {
            return false;
        };
        at += pos + 1;
    }
    true
}

fn lower_code_point(units: &[u16], index: usize) -> Option<String> {
    code_point_at(units, index).map(|c| c.to_lowercase().collect())
}

#[derive(Clone, Debug)]
struct PreparedName {
    folded: String,
    stripped_units: Vec<u16>,
    folded_units: Vec<u16>,
}

/// Best fuzzysort score of one term over subsequences starting at oracle word starts.
fn fuzzy_name_score(term_stripped: &str, term_folded: &str, name: &PreparedName) -> Option<f64> {
    let term_folded_units = utf16(term_folded);
    if !in_order_units(&term_folded_units, &name.folded_units) {
        return None;
    }
    let term_units = utf16(term_stripped);
    let first = lower_code_point(&term_units, 0)?;
    let mut best: Option<f64> = None;
    for start in 0..name.stripped_units.len() {
        if !word_start_units(&name.stripped_units, start)
            || lower_code_point(&name.stripped_units, start).as_deref() != Some(first.as_str())
        {
            continue;
        }
        let Some(hit) = fuzzysort_single(&term_units, &name.stripped_units[start..]) else {
            continue;
        };
        if word_start_units(&name.stripped_units, start + hit.first_index) {
            best = Some(best.map_or(hit.score, |old: f64| old.max(hit.score)));
        }
    }
    best
}

#[derive(Clone, Debug)]
struct PreparedKeys {
    fuzzy: Vec<PreparedName>,
    substring: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct TextSearchIndex<T> {
    items: Vec<T>,
    keys: Vec<PreparedKeys>,
}

impl<T: Clone> TextSearchIndex<T> {
    pub fn new(items: Vec<T>, keys: impl Fn(&T) -> SearchKeys) -> Self {
        let keys = items
            .iter()
            .map(|item| {
                let keys = keys(item);
                PreparedKeys {
                    fuzzy: keys
                        .fuzzy
                        .into_iter()
                        .filter(|v| !v.is_empty())
                        .map(|v| {
                            let stripped = strip(&v);
                            let folded = stripped.to_lowercase();
                            PreparedName {
                                stripped_units: utf16(&stripped),
                                folded_units: utf16(&folded),
                                folded,
                            }
                        })
                        .collect(),
                    substring: keys
                        .substring
                        .into_iter()
                        .filter(|v| !v.is_empty())
                        .map(|v| fold(&v))
                        .collect(),
                }
            })
            .collect();
        Self { items, keys }
    }

    pub fn update(&self, items: Vec<T>, keys: impl Fn(&T) -> SearchKeys) -> Self {
        Self::new(items, keys)
    }

    pub fn search(&self, query: &str) -> Vec<T> {
        let terms: Vec<(String, String)> = query
            .split_whitespace()
            .map(|term| (strip(term), fold(term)))
            .filter(|(_, folded)| !folded.is_empty())
            .collect();
        if terms.is_empty() {
            return self.items.clone();
        }
        let mut ranked: Vec<(usize, f64)> = Vec::new();
        'items: for (index, keys) in self.keys.iter().enumerate() {
            let mut total = 0.0;
            for (stripped, folded) in &terms {
                let mut best: Option<f64> = None;
                for name in &keys.fuzzy {
                    if name.folded.starts_with(folded) {
                        best = Some(best.map_or(FUZZY_PREFIX, |old| old.max(FUZZY_PREFIX)));
                    } else if name.folded.contains(folded) {
                        best = Some(best.map_or(FUZZY_SUBSTRING, |old| old.max(FUZZY_SUBSTRING)));
                    } else if let Some(score) = fuzzy_name_score(stripped, folded, name) {
                        best = Some(best.map_or(FUZZY_SUBSEQUENCE + score.min(0.99), |old| {
                            old.max(FUZZY_SUBSEQUENCE + score.min(0.99))
                        }));
                    }
                }
                for text in &keys.substring {
                    if text.contains(folded) {
                        best = Some(best.map_or(SUBSTRING, |old| old.max(SUBSTRING)));
                    }
                }
                let Some(hit) = best else {
                    continue 'items;
                };
                total += hit;
            }
            ranked.push((index, total));
        }
        ranked.sort_by(|left, right| right.1.total_cmp(&left.1).then(left.0.cmp(&right.0)));
        ranked
            .into_iter()
            .map(|(index, _)| self.items[index].clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_index<'a>(items: Vec<&'a str>) -> TextSearchIndex<&'a str> {
        TextSearchIndex::new(items, |s: &&str| SearchKeys {
            fuzzy: vec![(*s).into()],
            substring: vec![],
        })
    }

    #[test]
    fn fuzzy_terms_match_word_starts_not_noise() {
        let index = build_index(vec!["compact", "Refactor build", "Copy transcript"]);
        assert_eq!(index.search("cpt"), vec!["Copy transcript", "compact"]);
        assert!(index.search("fab").is_empty());
        assert_eq!(index.search("comp")[0], "compact");
    }

    #[test]
    fn camel_hump_word_starts_match_oracle() {
        let index = build_index(vec!["FooBar", "foo build"]);
        assert_eq!(index.search("br"), vec!["FooBar"]);
        assert_eq!(index.search("fb"), vec!["FooBar", "foo build"]);
    }

    #[test]
    fn fuzzysort_score_orders_word_start_alignment_first() {
        let index = build_index(vec!["filter", "f-t-r-x"]);
        assert_eq!(index.search("ftr"), vec!["f-t-r-x", "filter"]);
    }

    #[test]
    fn normalization_matches_oracle_width_diacritics_and_strokes() {
        assert_eq!(strip("ＷＥＢ Café Łódź"), "WEB Cafe Lodz");
        let index = build_index(vec!["Résumé"]);
        assert_eq!(index.search("re\u{0301}sm"), vec!["Résumé"]);
        assert_eq!(index.search("resm"), vec!["Résumé"]);
        let index = build_index(vec!["Łódź"]);
        assert_eq!(index.search("lodz"), vec!["Łódź"]);
    }

    #[test]
    fn non_bmp_unspaced_word_starts_match_oracle() {
        let index = build_index(vec!["中𠀀x-b"]);
        assert_eq!(index.search("𠀀b"), vec!["中𠀀x-b"]);
        let index = build_index(vec!["a 𠀀"]);
        assert!(index.search("x𠀀").is_empty());
    }

    #[test]
    fn oracle_workspace_examples_keep_tier_order() {
        #[derive(Clone)]
        struct Row {
            id: &'static str,
            description: &'static str,
        }
        let rows = vec![
            Row {
                id: "notes",
                description: "Keep model notes",
            },
            Row {
                id: "mxoxdxexl",
                description: "",
            },
            Row {
                id: "big-model",
                description: "",
            },
            Row {
                id: "model-list",
                description: "",
            },
        ];
        let index = TextSearchIndex::new(rows, |row: &Row| SearchKeys {
            fuzzy: vec![row.id.into()],
            substring: vec![row.description.into()],
        });
        let ids: Vec<&str> = index.search("model").iter().map(|row| row.id).collect();
        assert_eq!(ids, vec!["model-list", "big-model", "mxoxdxexl", "notes"]);
        let index = build_index(vec!["Open plugin manager", "Open plugin list"]);
        assert_eq!(index.search("plgn mngr"), vec!["Open plugin manager"]);
    }
}
