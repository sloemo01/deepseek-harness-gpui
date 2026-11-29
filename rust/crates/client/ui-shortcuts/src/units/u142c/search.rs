//! Row ordering and fuzzy search semantics used by the shortcut reference.
//!
//! This is a self-contained port of the `TextSearchIndex` behavior consumed by
//! the TypeScript component. The migration workspace lockfile cannot gain a new
//! dependency edge from this isolated crate, so the needed fuzzy-key subset is
//! implemented here without exposing a general search API.

use std::cmp::Ordering;

use super::{Row, row_sort_key};

const FUZZY_PREFIX: f64 = 4.0;
const FUZZY_SUBSTRING: f64 = 3.0;
const FUZZY_SUBSEQUENCE: f64 = 2.0;

fn is_unspaced(c: char) -> bool {
    matches!(c,
        '\u{4e00}'..='\u{9fff}'
        | '\u{3400}'..='\u{4dbf}'
        | '\u{f900}'..='\u{faff}'
        | '\u{3040}'..='\u{309f}'
        | '\u{30a0}'..='\u{30ff}'
        | '\u{ac00}'..='\u{d7af}'
        | '\u{1100}'..='\u{11ff}'
    )
}

fn unstroke(c: char) -> char {
    match c {
        'ø' => 'o',
        'Ø' => 'O',
        'ł' => 'l',
        'Ł' => 'L',
        'đ' | 'ð' => 'd',
        'Đ' | 'Ð' => 'D',
        'ı' => 'i',
        'ħ' => 'h',
        'Ħ' => 'H',
        'ŧ' => 't',
        'Ŧ' => 'T',
        other => other,
    }
}

fn compatibility_char(c: char) -> char {
    match c {
        // Fullwidth ASCII variants fold to their ASCII counterparts. This is
        // the product-relevant NFKC subset; arbitrary compatibility expansion
        // requires the unicode-normalization crate, which this isolated unit
        // cannot add without a shared lockfile edit.
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '\u{3000}' => ' ',
        other => other,
    }
}

fn strip(value: &str) -> String {
    value
        .chars()
        .map(compatibility_char)
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .map(unstroke)
        .collect()
}

fn fold(value: &str) -> String {
    strip(value).to_lowercase()
}

#[derive(Clone)]
struct PreparedName {
    stripped: String,
    folded: String,
}

impl PreparedName {
    fn new(value: &str) -> Self {
        let stripped = strip(value);
        Self {
            folded: stripped.to_lowercase(),
            stripped,
        }
    }

    fn starts(&self) -> Vec<usize> {
        let mut starts = Vec::new();
        let mut index = 0;
        for char in self.stripped.chars() {
            if utf16_word_start(&self.stripped, index) {
                starts.push(index);
            }
            index += char.len_utf16();
        }
        starts
    }
}

struct Term {
    stripped: String,
    folded: String,
}

fn in_order(term: &str, text: &str) -> bool {
    let mut at = 0;
    for char in term.chars() {
        match text[at..].find(char) {
            Some(position) => at += position + char.len_utf8(),
            None => return false,
        }
    }
    true
}

fn remap_fuzzysort(value: &str) -> String {
    value
        .chars()
        .map(|char| match char {
            '\\' => '/',
            '"' | '`' | '‘' | '’' | '‚' | '‛' | '“' | '”' | '„' | '‟' | '«' | '»' | '‹' | '›' => {
                '\''
            }
            '‐' | '–' | '—' | '−' => '-',
            '⁄' | '∕' => '/',
            '…' => '.',
            'ø' => 'o',
            'Ø' => 'O',
            'ł' => 'l',
            'Ł' => 'L',
            'đ' | 'ð' => 'd',
            'Đ' | 'Ð' => 'D',
            'ı' => 'i',
            'ħ' => 'h',
            'Ħ' => 'H',
            'ŧ' => 't',
            'Ŧ' => 'T',
            other => other,
        })
        .collect()
}

fn utf16_codes(value: &str) -> Vec<u16> {
    value.encode_utf16().collect()
}

fn utf16_slice(value: &str, start: usize) -> String {
    let mut units = 0;
    let mut byte = value.len();
    for (index, char) in value.char_indices() {
        if units == start {
            byte = index;
            break;
        }
        units += char.len_utf16();
    }
    if units == start && start == value.encode_utf16().count() {
        byte = value.len();
    }
    value[byte..].to_owned()
}

fn utf16_word_start(text: &str, index: usize) -> bool {
    if index == 0 {
        return true;
    }
    let mut units = 0;
    let mut previous = None;
    for char in text.chars() {
        if units == index {
            let previous = previous.unwrap_or('\0');
            return !previous.is_alphanumeric()
                || is_unspaced(char)
                || (char.is_uppercase() && previous.is_lowercase());
        }
        units += char.len_utf16();
        previous = Some(char);
    }
    false
}

#[derive(Clone)]
struct FuzzyTarget {
    lower: String,
    codes: Vec<u16>,
    beginnings: Vec<usize>,
    next: Vec<usize>,
}

impl FuzzyTarget {
    fn new(value: &str) -> Self {
        let remapped = remap_fuzzysort(value);
        let lower = remapped.to_lowercase();
        let codes = utf16_codes(&lower);
        let units = utf16_codes(&remapped);
        let mut beginnings = Vec::new();
        let mut was_upper = false;
        let mut was_alnum = false;
        for (index, code) in units.iter().copied().enumerate() {
            let upper = (65..=90).contains(&code);
            let alnum = upper || (97..=122).contains(&code) || (48..=57).contains(&code);
            if (upper && !was_upper) || !was_alnum || !alnum {
                beginnings.push(index);
            }
            was_upper = upper;
            was_alnum = alnum;
        }
        let mut next = vec![units.len(); units.len()];
        let mut fill = 0;
        for index in &beginnings {
            while fill < *index {
                next[fill] = *index;
                fill += 1;
            }
        }
        Self {
            lower,
            codes,
            beginnings,
            next,
        }
    }
}

fn utf16_contains_from(text: &str, needle: &str, start: usize) -> Option<usize> {
    let text = utf16_codes(text);
    let needle = utf16_codes(needle);
    if needle.is_empty() {
        return Some(start);
    }
    if start >= text.len() || needle.len() > text.len().saturating_sub(start) {
        return None;
    }
    (start..=text.len() - needle.len())
        .find(|index| text[*index..*index + needle.len()] == needle[..])
}

fn normalize_fuzzy_score(value: f64) -> f64 {
    if value == f64::NEG_INFINITY {
        0.0
    } else if value > 1.0 {
        value
    } else {
        std::f64::consts::E.powf((((-value + 1.0).powf(0.04307)) - 1.0) * -2.0)
    }
}

struct FuzzyHit {
    score: f64,
    first: usize,
}

fn calculate_score(
    matches: &[usize],
    target_len: usize,
    strict: bool,
    beginning_len: usize,
    substring: bool,
    substring_start: bool,
    substring_end: bool,
) -> f64 {
    let search_len = matches.len();
    let mut score = 0.0;
    let mut groups = 0.0;
    for index in 1..search_len {
        if matches[index] != matches[index - 1] + 1 {
            score -= matches[index] as f64;
            groups += 1.0;
        }
    }
    let unmatched = matches[search_len - 1] as f64 - matches[0] as f64 - (search_len - 1) as f64;
    score -= (12.0 + unmatched) * groups;
    if matches[0] != 0 {
        score -= matches[0] as f64 * matches[0] as f64 * 0.2;
    }
    if !strict {
        score *= 1000.0;
    } else if beginning_len > 24 {
        score *= (beginning_len - 24) as f64 * 10.0;
    }
    let length_penalty = (target_len as f64 - search_len as f64) / 2.0;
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

fn fuzzy_algorithm(query: &[u16], query_lower: &str, target: &FuzzyTarget) -> Option<FuzzyHit> {
    let target_len = target.codes.len();
    let search_len = query.len();
    let mut simple = vec![0; search_len];
    let mut search_i = 0;
    let mut target_i = 0;
    loop {
        if query[search_i] == target.codes[target_i] {
            simple[search_i] = target_i;
            search_i += 1;
            if search_i == search_len {
                break;
            }
        }
        target_i += 1;
        if target_i >= target_len {
            return None;
        }
    }

    if search_len == 1 {
        let mut first = simple[0];
        let mut strict = false;
        for beginning in &target.beginnings {
            if !strict && query[0] == target.codes[*beginning] {
                first = *beginning;
                strict = true;
            }
        }
        let mut score = if first == 0 {
            0.0
        } else {
            -(first as f64) * first as f64 * 0.2
        };
        if !strict {
            score *= 1000.0;
        } else if target.beginnings.len() > 24 {
            score *= (target.beginnings.len() - 24) as f64 * 10.0;
        }
        return Some(FuzzyHit {
            score: score - (target_len as f64 - 1.0),
            first,
        });
    }

    let substring_i = utf16_contains_from(&target.lower, query_lower, simple[0]);
    let is_substring = substring_i.is_some();
    let mut substring_start = substring_i.is_some_and(|index| {
        index == 0 || target.next.get(index.wrapping_sub(1)).copied() == Some(index)
    });
    let mut strict = substring_start && substring_i == Some(simple[0]);
    let mut strict_matches = Vec::with_capacity(search_len);
    if !strict {
        target_i = if simple[0] == 0 {
            0
        } else {
            target.next[simple[0] - 1]
        };
        search_i = 0;
        let mut backtracks = 0;
        if target_i != target_len {
            loop {
                if target_i >= target_len {
                    if search_i == 0 || {
                        backtracks += 1;
                        backtracks > 200
                    } {
                        break;
                    }
                    search_i -= 1;
                    let previous = strict_matches.pop().unwrap_or(0);
                    target_i = target.next[previous];
                } else if query[search_i] == target.codes[target_i] {
                    strict_matches.push(target_i);
                    search_i += 1;
                    if search_i == search_len {
                        strict = true;
                        break;
                    }
                    target_i += 1;
                } else {
                    target_i = target.next[target_i];
                }
            }
        }
    }

    let mut substring_index = substring_i;
    if let Some(index) = substring_i.filter(|_| !substring_start) {
        let mut beginning = 0;
        while beginning < target_len {
            if beginning > index {
                let mut same = 0;
                while same < search_len
                    && beginning + same < target_len
                    && query[same] == target.codes[beginning + same]
                {
                    same += 1;
                }
                if same == search_len {
                    substring_index = Some(beginning);
                    substring_start = true;
                    break;
                }
            }
            beginning = target.next[beginning];
        }
    }

    let matches = if is_substring && (!strict || substring_start) {
        let index = substring_index.unwrap_or(0);
        (0..search_len).map(|offset| index + offset).collect()
    } else if !strict {
        simple.clone()
    } else {
        strict_matches
    };
    let match_end = matches[search_len - 1] + 1;
    let contiguous = match_end - matches[0] == search_len;
    let substring_end = is_substring
        && contiguous
        && (match_end == target_len || target.next.get(match_end - 1).copied() == Some(match_end));
    let raw = calculate_score(
        &matches,
        target_len,
        strict,
        target.beginnings.len(),
        is_substring,
        substring_start,
        substring_end,
    );
    Some(FuzzyHit {
        score: raw,
        first: matches[0],
    })
}

fn lower_bound(values: &[usize], value: usize) -> usize {
    let mut start = 0;
    let mut end = values.len();
    while start < end {
        let middle = (start + end) / 2;
        if values[middle] < value {
            start = middle + 1;
        } else {
            end = middle;
        }
    }
    start
}

fn fuzzy_algorithm2(query: &[u16], query_lower: &str, target: &FuzzyTarget) -> Option<FuzzyHit> {
    let codes = &target.codes;
    let target_len = codes.len();
    let first_code = query[0];
    let second_code = query[1];
    let mut first = 0;
    while first >= target_len || codes[first] != first_code {
        first += 1;
        if first >= target_len {
            return None;
        }
    }
    let mut second = first + 1;
    while second >= target_len || codes[second] != second_code {
        second += 1;
        if second >= target_len {
            return None;
        }
    }

    let beginnings = &target.beginnings;
    let end = beginnings.len();
    let substring_i = utf16_contains_from(&target.lower, query_lower, first);
    let substring = substring_i.is_some();
    let mut low = substring_i
        .map(|index| lower_bound(beginnings, index))
        .unwrap_or(0);
    let mut substring_start =
        substring_i.is_some_and(|index| low < end && beginnings[low] == index);
    let mut strict = substring_start && substring_i == Some(first);

    if !strict {
        let mut first_beginning = 0;
        while first_beginning < end && beginnings[first_beginning] < first {
            first_beginning += 1;
        }
        let mut backtracks = 0;
        while first_beginning < end {
            let strict_first = beginnings[first_beginning];
            if codes[strict_first] != first_code {
                first_beginning += 1;
                continue;
            }
            let consecutive = strict_first + 1;
            if consecutive < target_len && codes[consecutive] == second_code {
                first = strict_first;
                second = consecutive;
                strict = true;
                break;
            }
            let mut second_beginning = first_beginning + 1;
            while second_beginning < end && beginnings[second_beginning] <= consecutive {
                second_beginning += 1;
            }
            while second_beginning < end && codes[beginnings[second_beginning]] != second_code {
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

    let mut substring_index = substring_i;
    if let Some(index) = substring_i.filter(|_| !substring_start) {
        while low < end && beginnings[low] <= index {
            low += 1;
        }
        while low < end {
            let candidate = beginnings[low];
            if codes[candidate] == first_code
                && candidate + 1 < target_len
                && codes[candidate + 1] == second_code
            {
                substring_index = Some(candidate);
                substring_start = true;
                break;
            }
            low += 1;
        }
    }

    if substring
        && (!strict || substring_start)
        && let Some(index) = substring_index
    {
        first = index;
        second = index + 1;
    }

    let mut score = if second == first + 1 {
        0.0
    } else {
        first as f64 - second as f64 * 2.0 - 11.0
    };
    if first != 0 {
        score -= first as f64 * first as f64 * 0.2;
    }
    if !strict {
        score *= 1000.0;
    } else if end > 24 {
        score *= (end - 24) as f64 * 10.0;
    }
    let length_penalty = (target_len as f64 - 2.0) / 2.0;
    score -= length_penalty;
    if substring {
        score /= 5.0;
    }
    if substring_start {
        score /= 5.0;
    }
    score -= length_penalty;
    let substring_end = substring
        && second == first + 1
        && (second + 1 == target_len
            || beginnings.get(lower_bound(beginnings, second + 1)).copied() == Some(second + 1));
    Some(FuzzyHit {
        score: if substring_end {
            score + 4.0_f64.min(-score / 2.0)
        } else {
            score
        },
        first,
    })
}

fn fuzzysort_single(term: &str, target: &str) -> Option<FuzzyHit> {
    if term.is_empty() || target.is_empty() {
        return None;
    }
    let query = remap_fuzzysort(term).trim().to_lowercase();
    if query.is_empty() {
        return None;
    }
    let codes = utf16_codes(&query);
    let target = FuzzyTarget::new(target);
    let hit = if codes.len() == 2 {
        fuzzy_algorithm2(&codes, &query, &target)
    } else {
        fuzzy_algorithm(&codes, &query, &target)
    }?;
    Some(FuzzyHit {
        score: normalize_fuzzy_score(hit.score),
        first: hit.first,
    })
}

fn fuzzy_name_score(term: &Term, name: &PreparedName) -> Option<f64> {
    if !in_order(&term.folded, &name.folded) {
        return None;
    }
    let first = term.stripped.chars().next()?.to_lowercase().next()?;
    let mut best = None;
    for start in name.starts() {
        let Some(start_char) = utf16_slice(&name.stripped, start).chars().next() else {
            continue;
        };
        if start_char.to_lowercase().next()? != first {
            continue;
        }
        let tail = utf16_slice(&name.stripped, start);
        if let Some(hit) = fuzzysort_single(&term.stripped, &tail)
            && utf16_word_start(&name.stripped, start + hit.first)
        {
            best = Some(best.map_or(hit.score, |b: f64| b.max(hit.score)));
        }
    }
    best
}

fn term_score(term: &Term, names: &[PreparedName]) -> Option<f64> {
    let mut best = None;
    for name in names {
        let score = match name.folded.find(&term.folded) {
            Some(0) => Some(FUZZY_PREFIX),
            Some(_) => Some(FUZZY_SUBSTRING),
            None => fuzzy_name_score(term, name).map(|score| FUZZY_SUBSEQUENCE + score.min(0.99)),
        };
        if let Some(score) = score {
            best = Some(best.map_or(score, |b: f64| b.max(score)));
        }
    }
    best
}

fn compare_ids(left: &str, right: &str) -> Ordering {
    row_sort_key(left).cmp(&row_sort_key(right))
}

/// Return row indexes in the reference's product order when `query` is blank,
/// or in search-relevance order with product order breaking equal scores.
pub(crate) fn search_rows(rows: &[Row], query: &str) -> Vec<usize> {
    let mut ordered: Vec<usize> = (0..rows.len()).collect();
    ordered.sort_by(|left, right| compare_ids(&rows[*left].id, &rows[*right].id));
    let terms: Vec<Term> = query
        .split_whitespace()
        .map(|term| Term {
            stripped: strip(term),
            folded: fold(term),
        })
        .filter(|term| !term.folded.is_empty())
        .collect();
    if terms.is_empty() {
        return ordered;
    }
    let mut ranked = Vec::new();
    for (order, row_index) in ordered.iter().enumerate() {
        let row = &rows[*row_index];
        let compact_keys: String = row
            .keys
            .iter()
            .filter(|key| key.as_str() != "+")
            .cloned()
            .collect();
        let plus_keys: String = row
            .keys
            .iter()
            .filter(|key| key.as_str() != "+")
            .cloned()
            .collect::<Vec<_>>()
            .join("+");
        let mut names = vec![Some(row.label.clone())];
        if row.editable {
            names.extend(row.aliases.iter().cloned().map(Some));
            names.push(Some(plus_keys));
            names.push(Some(compact_keys));
            names.push(row.aria.clone());
            names.push(row.aria.as_ref().map(|aria| aria.replace("Meta", "Cmd")));
        } else {
            names.push(Some(row.id.clone()));
            names.push(Some(row.keys.join(" ")));
        }
        let names: Vec<PreparedName> = names
            .into_iter()
            .flatten()
            .filter(|value| !value.is_empty())
            .map(|value| PreparedName::new(&value))
            .collect();
        let mut score = 0.0;
        let mut matched = true;
        for term in &terms {
            match term_score(term, &names) {
                Some(hit) => score += hit,
                None => {
                    matched = false;
                    break;
                }
            }
        }
        if matched {
            ranked.push((order, *row_index, score));
        }
    }
    ranked.sort_by(|left, right| {
        right
            .2
            .total_cmp(&left.2)
            .then_with(|| left.0.cmp(&right.0))
    });
    ranked.into_iter().map(|(_, index, _)| index).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u142c::Group;

    fn row(id: &str, label: &str, aliases: &[&str], keys: &[&str]) -> Row {
        Row {
            id: id.into(),
            label: label.into(),
            group: Group::Application,
            keys: keys.iter().map(|key| key.to_string()).collect(),
            aliases: aliases.iter().map(|key| key.to_string()).collect(),
            aria: None,
            editable: true,
            modified: false,
            has_binding: !keys.is_empty(),
        }
    }

    #[test]
    fn product_order_breaks_equal_search_scores_and_relevance_wins() {
        let rows = vec![
            row("extension.alpha", "Extension", &["action", "search"], &[]),
            row("session.new", "Alpha", &["action", "s-e-a-r-c-h"], &[]),
            row("shortcuts.open", "Zulu", &["action", "s-e-a-r-c-h"], &[]),
        ];
        let labels = |query: &str| {
            search_rows(&rows, query)
                .into_iter()
                .map(|index| rows[index].label.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(labels("action"), vec!["Zulu", "Alpha", "Extension"]);
        assert_eq!(labels("search"), vec!["Extension", "Zulu", "Alpha"]);
        assert_eq!(labels(""), vec!["Zulu", "Alpha", "Extension"]);
    }

    #[test]
    fn fuzzysort_scores_match_the_oracle_algorithm() {
        let cases = [
            ("act", "action", 0.9221535392704971, 0),
            ("ac", "action", 0.905482540484434, 0),
            ("ao", "action", 0.3474346220624262, 0),
            ("sdb", "Toggle left sidebar", 0.2825523530463258, 12),
            ("tl", "Toggle left sidebar", 0.7034851840510209, 0),
            ("ft", "fontSize.increase", 0.3525167246255029, 0),
            ("lttl", "Latest title", 0.28894172242908867, 0),
            ("fab", "Refactor build", 0.33193002749594847, 2),
            ("obo", "o boo", 0.7671004165787753, 0),
            ("l", "Latest title", 0.7977787311588389, 0),
            ("lt", "Latest title", 0.7162112133813928, 0),
            ("tt", "Latest title", 0.34553797774009926, 2),
            ("a", "abcdef", 0.851757231483874, 0),
            ("ab", "abcdef", 0.905482540484434, 0),
            ("abc", "a-b-c", 0.7142402967040917, 0),
        ];
        for (query, target, score, first) in cases {
            let hit = fuzzysort_single(query, target).unwrap_or_else(|| {
                panic!("{query:?} must match {target:?}");
            });
            assert!(
                (hit.score - score).abs() < 0.0000000000001,
                "{query:?}/{target:?}: {} != {score}",
                hit.score
            );
            assert_eq!(hit.first, first, "{query:?}/{target:?}");
        }
        assert!(fuzzysort_single("cmd", "Meta+B").is_none());
        assert!(fuzzysort_single("xz", "action").is_none());
    }

    #[test]
    fn keycap_and_alias_queries_match_without_catalog_ids() {
        let mut row = row(
            "sidebar.left.toggle",
            "Toggle left sidebar",
            &["sidebar", "toggle left sidebar"],
            &["⌘", "B"],
        );
        row.aria = Some("Meta+B".into());
        let rows = vec![row];
        assert_eq!(search_rows(&rows, " sDBr "), [0]);
        assert_eq!(search_rows(&rows, "⌘B"), [0]);
        assert_eq!(search_rows(&rows, "Cmd+B"), [0]);
        assert!(search_rows(&rows, "sidebar.left.toggle").is_empty());
    }
}
