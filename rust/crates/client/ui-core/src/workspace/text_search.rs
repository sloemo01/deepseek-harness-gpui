//! Multilingual fuzzy search used by session and workspace pickers.
//!
//! This is the Rust counterpart of `dsh-util-text-search`: every whitespace
//! term must match one key, fuzzy keys rank prefix/substring/word-start
//! subsequences ahead of opaque substring keys, and equal ranks retain product
//! order. Normalization is case-, width-, and combining-diacritic-insensitive.

pub const FUZZY_PREFIX: f32 = 4.0;
pub const FUZZY_SUBSTRING: f32 = 3.0;
pub const FUZZY_SUBSEQUENCE: f32 = 2.0;
pub const SUBSTRING: f32 = 1.0;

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

/// Canonical Latin decompositions with combining marks in U+0300–U+036F removed.
fn latin_without_marks(c: char) -> char {
    match c {
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' | 'Ǎ' | 'Ǟ' | 'Ǡ' | 'Ǻ' | 'Ȁ' | 'Ȃ'
        | 'Ȧ' | 'Ḁ' | 'Ạ' | 'Ả' | 'Ấ' | 'Ầ' | 'Ẩ' | 'Ẫ' | 'Ậ' | 'Ắ' | 'Ằ' | 'Ẳ' | 'Ẵ' | 'Ặ' => 'A',
        'Ḃ' | 'Ḅ' | 'Ḇ' => 'B',
        'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' | 'Ḉ' => 'C',
        'Ď' | 'Ḋ' | 'Ḍ' | 'Ḏ' | 'Ḑ' | 'Ḓ' => 'D',
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' | 'Ȅ' | 'Ȇ' | 'Ȩ' | 'Ḕ' | 'Ḗ'
        | 'Ḙ' | 'Ḛ' | 'Ḝ' | 'Ẹ' | 'Ẻ' | 'Ẽ' | 'Ế' | 'Ề' | 'Ể' | 'Ễ' | 'Ệ' => 'E',
        'Ḟ' => 'F',
        'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' | 'Ǧ' | 'Ǵ' | 'Ḡ' => 'G',
        'Ĥ' | 'Ȟ' | 'Ḣ' | 'Ḥ' | 'Ḧ' | 'Ḩ' | 'Ḫ' => 'H',
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' | 'Ǐ' | 'Ȉ' | 'Ȋ' | 'Ḭ' | 'Ḯ' | 'Ỉ' | 'Ị' => 'I',
        'Ĵ' => 'J',
        'Ķ' | 'Ǩ' | 'Ḱ' | 'Ḳ' | 'Ḵ' => 'K',
        'Ĺ' | 'Ļ' | 'Ľ' | 'Ḷ' | 'Ḹ' | 'Ḻ' | 'Ḽ' => 'L',
        'Ḿ' | 'Ṁ' | 'Ṃ' => 'M',
        'Ñ' | 'Ń' | 'Ņ' | 'Ň' | 'Ǹ' | 'Ṅ' | 'Ṇ' | 'Ṉ' | 'Ṋ' => 'N',
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ō' | 'Ŏ' | 'Ő' | 'Ơ' | 'Ǒ' | 'Ǫ' | 'Ǭ' | 'Ȍ' | 'Ȏ' | 'Ȫ' | 'Ȭ'
        | 'Ȯ' | 'Ȱ' | 'Ṍ' | 'Ṏ' | 'Ṑ' | 'Ṓ' | 'Ọ' | 'Ỏ' | 'Ố' | 'Ồ' | 'Ổ' | 'Ỗ' | 'Ộ' | 'Ớ' | 'Ờ' | 'Ở'
        | 'Ỡ' | 'Ợ' => 'O',
        'Ṕ' | 'Ṗ' => 'P',
        'Ŕ' | 'Ŗ' | 'Ř' | 'Ȑ' | 'Ȓ' | 'Ṙ' | 'Ṛ' | 'Ṝ' | 'Ṟ' => 'R',
        'Ś' | 'Ŝ' | 'Ş' | 'Š' | 'Ș' | 'Ṡ' | 'Ṣ' | 'Ṥ' | 'Ṧ' | 'Ṩ' => 'S',
        'Ţ' | 'Ť' | 'Ț' | 'Ṫ' | 'Ṭ' | 'Ṯ' | 'Ṱ' => 'T',
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' | 'Ư' | 'Ǔ' | 'Ǖ' | 'Ǘ' | 'Ǚ' | 'Ǜ'
        | 'Ȕ' | 'Ȗ' | 'Ṳ' | 'Ṵ' | 'Ṷ' | 'Ṹ' | 'Ṻ' | 'Ụ' | 'Ủ' | 'Ứ' | 'Ừ' | 'Ử' | 'Ữ' | 'Ự' => 'U',
        'Ṽ' | 'Ṿ' => 'V',
        'Ŵ' | 'Ẁ' | 'Ẃ' | 'Ẅ' | 'Ẇ' | 'Ẉ' => 'W',
        'Ẋ' | 'Ẍ' => 'X',
        'Ý' | 'Ŷ' | 'Ÿ' | 'Ȳ' | 'Ẏ' | 'Ỳ' | 'Ỵ' | 'Ỷ' | 'Ỹ' => 'Y',
        'Ź' | 'Ż' | 'Ž' | 'Ẑ' | 'Ẓ' | 'Ẕ' => 'Z',
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ǟ' | 'ǡ' | 'ǻ' | 'ȁ' | 'ȃ'
        | 'ȧ' | 'ḁ' | 'ạ' | 'ả' | 'ấ' | 'ầ' | 'ẩ' | 'ẫ' | 'ậ' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' => 'a',
        'ḃ' | 'ḅ' | 'ḇ' => 'b',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' | 'ḉ' => 'c',
        'ď' | 'ḋ' | 'ḍ' | 'ḏ' | 'ḑ' | 'ḓ' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ȅ' | 'ȇ' | 'ȩ' | 'ḕ' | 'ḗ'
        | 'ḙ' | 'ḛ' | 'ḝ' | 'ẹ' | 'ẻ' | 'ẽ' | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ' => 'e',
        'ḟ' => 'f',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' | 'ǧ' | 'ǵ' | 'ḡ' => 'g',
        'ĥ' | 'ȟ' | 'ḣ' | 'ḥ' | 'ḧ' | 'ḩ' | 'ḫ' | 'ẖ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ǐ' | 'ȉ' | 'ȋ' | 'ḭ' | 'ḯ' | 'ỉ' | 'ị' => 'i',
        'ĵ' | 'ǰ' => 'j',
        'ķ' | 'ǩ' | 'ḱ' | 'ḳ' | 'ḵ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ḷ' | 'ḹ' | 'ḻ' | 'ḽ' => 'l',
        'ḿ' | 'ṁ' | 'ṃ' => 'm',
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ǹ' | 'ṅ' | 'ṇ' | 'ṉ' | 'ṋ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ō' | 'ŏ' | 'ő' | 'ơ' | 'ǒ' | 'ǫ' | 'ǭ' | 'ȍ' | 'ȏ' | 'ȫ' | 'ȭ'
        | 'ȯ' | 'ȱ' | 'ṍ' | 'ṏ' | 'ṑ' | 'ṓ' | 'ọ' | 'ỏ' | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ' | 'ớ' | 'ờ' | 'ở'
        | 'ỡ' | 'ợ' => 'o',
        'ṕ' | 'ṗ' => 'p',
        'ŕ' | 'ŗ' | 'ř' | 'ȑ' | 'ȓ' | 'ṙ' | 'ṛ' | 'ṝ' | 'ṟ' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' | 'ṡ' | 'ṣ' | 'ṥ' | 'ṧ' | 'ṩ' => 's',
        'ţ' | 'ť' | 'ț' | 'ṫ' | 'ṭ' | 'ṯ' | 'ṱ' | 'ẗ' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' | 'ǔ' | 'ǖ' | 'ǘ' | 'ǚ' | 'ǜ'
        | 'ȕ' | 'ȗ' | 'ṳ' | 'ṵ' | 'ṷ' | 'ṹ' | 'ṻ' | 'ụ' | 'ủ' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' => 'u',
        'ṽ' | 'ṿ' => 'v',
        'ŵ' | 'ẁ' | 'ẃ' | 'ẅ' | 'ẇ' | 'ẉ' | 'ẘ' => 'w',
        'ẋ' | 'ẍ' => 'x',
        'ý' | 'ÿ' | 'ŷ' | 'ȳ' | 'ẏ' | 'ẙ' | 'ỳ' | 'ỵ' | 'ỷ' | 'ỹ' => 'y',
        'ź' | 'ż' | 'ž' | 'ẑ' | 'ẓ' | 'ẕ' => 'z',
        'Ǣ' | 'Ǽ' => 'Æ',
        'Ǿ' => 'Ø',
        'ǣ' | 'ǽ' => 'æ',
        'ǿ' => 'ø',
        'ẛ' => 'ſ',
        'Ǯ' => 'Ʒ',
        'ǯ' => 'ʒ',
        other => other,
    }
}

/// Width- and diacritic-insensitive form that preserves case for camel humps.
pub fn strip(value: &str) -> String {
    if value.is_ascii() {
        return value.to_owned();
    }
    // Fold full-width ASCII and Latin accents without transliterating other scripts.
    value
        .chars()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .map(|c| match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            other => stroked(latin_without_marks(other)),
        })
        .collect()
}

pub fn fold(value: &str) -> String {
    strip(value).to_lowercase()
}

/// Characters other than those of words that may stand between the words of a phrase.
const PHRASE_GAP: usize = 3;

/// How closely the keys of a match hold the search text, closest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Closeness {
    /// Its terms in order, next to each other.
    Phrase,
    /// Every term as a whole word.
    Words,
    /// Every term, some of them inside longer words.
    Parts,
    /// Some term only by its letters in order.
    Loose,
}

/// How closely `keys`, which match `query`, hold its terms.
pub fn closeness(keys: &[String], query: &str) -> Closeness {
    let terms: Vec<String> = query.split_whitespace().map(fold).filter(|term| !term.is_empty()).collect();
    let keys: Vec<String> = keys.iter().map(|key| fold(key)).collect();
    if terms.is_empty() || !terms.iter().all(|term| keys.iter().any(|key| key.contains(term.as_str()))) {
        Closeness::Loose
    } else if terms.len() > 1 && keys.iter().any(|key| holds_phrase(key, &terms)) {
        Closeness::Phrase
    } else if terms.iter().all(|term| keys.iter().any(|key| holds_word(key, term))) {
        Closeness::Words
    } else {
        Closeness::Parts
    }
}

fn joins(left: Option<char>, right: Option<char>) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| is_word_char(c) || c == '_');
    word(left) && word(right)
}

fn holds_word(key: &str, term: &str) -> bool {
    key.match_indices(term).any(|(at, _)| {
        !joins(key[..at].chars().next_back(), term.chars().next())
            && !joins(term.chars().next_back(), key[at + term.len()..].chars().next())
    })
}

fn holds_phrase(key: &str, terms: &[String]) -> bool {
    let after = |end: usize, term: &str| {
        let mut gaps = key[end..].char_indices();
        for _ in 0..=PHRASE_GAP {
            let (at, c) = gaps.next()?;
            if key[end + at..].starts_with(term) {
                return Some(end + at + term.len());
            }
            if is_word_char(c) || c == '_' {
                return None;
            }
        }
        None
    };
    key.match_indices(terms[0].as_str())
        .any(|(at, _)| terms[1..].iter().try_fold(at + terms[0].len(), |end, term| after(end, term)).is_some())
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
}
fn unspaced(c: char) -> bool {
    matches!(c,
        '\u{4e00}'..='\u{9fff}' | '\u{3400}'..='\u{4dbf}' |
        '\u{3040}'..='\u{30ff}' | '\u{ac00}'..='\u{d7af}')
}

/// Whether `text[index]` starts a word in the same sense as the Web search:
/// after a separator, at a lower-to-upper camel hump, or every character in
/// scripts written without spaces.
pub fn word_start(text: &str, index: usize) -> bool {
    if index == 0 {
        return true;
    }
    let Some(char) = text.get(index..).and_then(|s| s.chars().next()) else {
        return false;
    };
    let Some(previous) = text.get(..index).and_then(|s| s.chars().next_back()) else {
        return false;
    };
    !is_word_char(previous) || unspaced(char) || (char.is_uppercase() && previous.is_lowercase())
}

fn in_order(term: &str, text: &str) -> bool {
    let mut at = 0;
    for ch in term.chars() {
        let Some(pos) = text.get(at..).and_then(|tail| tail.find(ch)) else {
            return false;
        };
        at += pos + ch.len_utf8();
    }
    true
}

/// Subsequence score in `[0,1)`. It rewards compact aligned spans and word
/// starts; exact/contiguous hits are classified by higher tiers before this.
fn subsequence_score(term: &str, name: &str) -> Option<f32> {
    let folded_term = fold(term);
    let stripped = strip(name);
    let folded_name = folded_term.as_str();
    let folded_target = strip(name).to_lowercase();
    if folded_term.is_empty() || !in_order(&folded_term, &folded_target) {
        return None;
    }
    let first = folded_term.chars().next()?;
    let mut best: Option<f32> = None;
    for (start, ch) in stripped.char_indices() {
        if ch.to_lowercase().next() != Some(first) || !word_start(&stripped, start) {
            continue;
        }
        let tail = &stripped[start..];
        let mut positions = Vec::with_capacity(folded_term.chars().count());
        let mut at = 0;
        let mut ok = true;
        for needle in folded_term.chars() {
            match tail.get(at..).and_then(|rest| rest.find(needle)) {
                Some(pos) => {
                    positions.push(at + pos);
                    at += pos + needle.len_utf8();
                }
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            continue;
        }
        let span = positions.last().copied().unwrap_or(0) + first.len_utf8()
            - positions.first().copied().unwrap_or(0);
        let len = tail.chars().count().max(1) as f32;
        let density = folded_term.chars().count() as f32 / span.max(1) as f32;
        let brevity = folded_term.chars().count() as f32 / len;
        let score = (0.72 * density + 0.28 * brevity).min(0.99);
        best = Some(best.map_or(score, |old: f32| old.max(score)));
    }
    let _ = folded_name;
    best
}

#[derive(Clone, Debug)]
struct PreparedKeys {
    fuzzy: Vec<(String, String)>,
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
                            (stripped, folded)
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
        let mut ranked: Vec<(usize, f32)> = Vec::new();
        'items: for (index, keys) in self.keys.iter().enumerate() {
            let mut total = 0.0;
            for (stripped, folded) in &terms {
                let mut best: Option<f32> = None;
                for (_, name_folded) in &keys.fuzzy {
                    if name_folded.starts_with(folded) {
                        best = Some(best.map_or(FUZZY_PREFIX, |old| old.max(FUZZY_PREFIX)));
                    } else if name_folded.contains(folded) {
                        best = Some(best.map_or(FUZZY_SUBSTRING, |old| old.max(FUZZY_SUBSTRING)));
                    } else if let Some(score) = subsequence_score(stripped, name_folded) {
                        best = Some(best.map_or(FUZZY_SUBSEQUENCE + score, |old| {
                            old.max(FUZZY_SUBSEQUENCE + score)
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

    #[test]
    fn workspace_search_matches_precomposed_latin_accents() {
        let index = TextSearchIndex::new(
            vec!["Café", "Cafe\u{301}", "Việt Nam", "Tea"],
            |label| SearchKeys { fuzzy: vec![(*label).into()], substring: vec![] },
        );
        for query in ["Cafe", "CAFÉ", "Cafe\u{301}"] {
            assert_eq!(index.search(query), ["Café", "Cafe\u{301}"], "query: {query}");
        }
        assert_eq!(index.search("VIET NAM"), ["Việt Nam"]);
        assert_eq!(strip("Ǻngström ŁÓDŹ"), "Angstrom LODZ");
    }

    #[test]
    fn fuzzy_terms_match_word_starts_not_noise() {
        let index = TextSearchIndex::new(
            vec!["compact", "Refactor build", "Copy transcript"],
            |s: &&str| SearchKeys {
                fuzzy: vec![(*s).into()],
                substring: vec![],
            },
        );
        assert_eq!(index.search("cpt"), vec!["compact", "Copy transcript"]);
        assert!(index.search("fab").is_empty());
        assert_eq!(index.search("comp")[0], "compact");
    }

    #[test]
    fn a_match_is_as_close_as_its_words_are_whole() {
        let of = |key: &str, query: &str| closeness(&[key.to_owned(), "/work".to_owned()], query);
        assert_eq!(of("npm: missing script", "Missing SCRIPT"), Closeness::Phrase);
        assert_eq!(of("the missing - script", "missing script"), Closeness::Phrase);
        assert_eq!(of("script is missing", "missing script"), Closeness::Words);
        assert_eq!(of("missing", "missing work"), Closeness::Words);
        assert_eq!(of("missingDescription scripts", "missing script"), Closeness::Parts);
        assert_eq!(of("missing", "missing"), Closeness::Words);
        assert_eq!(of("make it so", "mis"), Closeness::Loose);
    }
}
