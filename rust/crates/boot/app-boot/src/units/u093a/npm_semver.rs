//! The version ranges of npm's `semver` 7.8.6 with `includePrerelease`, which
//! plugin manifests are written in. As there, a range is rewritten step by step
//! into plain comparisons; the semver crate's own requirements follow Cargo.

use std::cmp::Ordering;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use semver::Version;

/// One version of a range, whose parts may be missing or wildcards:
/// major, minor, patch, pre-release.
macro_rules! partial {
    () => {
        r"[v=\s]*(0|[1-9][0-9]*|[xX*])(?:\.(0|[1-9][0-9]*|[xX*])(?:\.(0|[1-9][0-9]*|[xX*])(?:-([0-9A-Za-z.-]+))?)?)?"
    };
}

static BUILD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\+[0-9A-Za-z.-]+").unwrap());
static OPERATOR_SPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([<>]=?|=|\^|~>?)\s+").unwrap());
static HYPHEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(concat!("^", partial!(), r"\s+-\s+", partial!(), "$")).unwrap());
static CARET: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!(r"^\^", partial!(), "$")).unwrap());
static TILDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!("^~>?", partial!(), "$")).unwrap());
static WILDCARD: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!("^([<>]?=?)", partial!(), "$")).unwrap());

/// The parts of a [`partial!`] match that begins at group `at`; `None` for a
/// missing or wildcard number.
struct Partial<'t> {
    major: Option<u64>,
    minor: Option<u64>,
    patch: Option<u64>,
    pre: Option<&'t str>,
}

impl<'t> Partial<'t> {
    fn new(found: &Captures<'t>, at: usize) -> Self {
        let number = |group| found.get(group)?.as_str().parse().ok();
        Self { major: number(at), minor: number(at + 1), patch: number(at + 2), pre: found.get(at + 3).map(|pre| pre.as_str()) }
    }

    /// The lowest version it stands for. A full version starts at itself; the
    /// pre-releases before `1.2.0` belong to `1.2`.
    fn lowest(&self) -> Option<String> {
        let major = self.major?;
        Some(match (self.minor, self.patch, self.pre) {
            (None, ..) => format!(">={major}.0.0-0"),
            (Some(minor), None, _) => format!(">={major}.{minor}.0-0"),
            (Some(minor), Some(patch), None) => format!(">={major}.{minor}.{patch}"),
            (Some(minor), Some(patch), Some(pre)) => format!(">={major}.{minor}.{patch}-{pre}"),
        })
    }

    /// The end of `^`: the next version that changes the first nonzero number.
    fn caret_end(&self) -> Option<String> {
        Some(match (self.major?, self.minor, self.patch) {
            (0, Some(0), Some(patch)) => format!("<0.0.{}-0", patch + 1),
            (0, Some(minor), _) => format!("<0.{}.0-0", minor + 1),
            (major, ..) => format!("<{}.0.0-0", major + 1),
        })
    }

    /// The end of `~` and of a partial version: the next minor version, or the
    /// next major one without a minor.
    fn minor_end(&self) -> Option<String> {
        let major = self.major?;
        Some(match self.minor {
            Some(minor) => format!("<{major}.{}.0-0", minor + 1),
            None => format!("<{}.0.0-0", major + 1),
        })
    }
}

/// `a - b`: both ends included, with all versions a partial end stands for.
fn hyphen(range: &str) -> Option<String> {
    let found = HYPHEN.captures(range)?;
    let (from, to) = (Partial::new(&found, 1), Partial::new(&found, 5));
    let mut lowest = from.lowest().unwrap_or_default();
    if from.patch.is_some() && from.pre.is_none() {
        lowest += "-0";
    }
    let end = match (to.major, to.minor, to.patch, to.pre) {
        (Some(major), Some(minor), Some(patch), Some(pre)) => format!("<={major}.{minor}.{patch}-{pre}"),
        (Some(major), Some(minor), Some(patch), None) => format!("<{major}.{minor}.{}-0", patch + 1),
        _ => to.minor_end().unwrap_or_default(),
    };
    Some(format!("{lowest} {end}"))
}

/// A `^`, `~` or partial version as plain comparisons; anything else unchanged.
fn plain(comparator: &str) -> String {
    let span = |start: Option<String>, end: Option<String>| start.zip(end).map(|(a, b)| format!("{a} {b}")).unwrap_or_default();
    if let Some(found) = CARET.captures(comparator) {
        let version = Partial::new(&found, 1);
        return span(version.lowest(), version.caret_end());
    }
    if let Some(found) = TILDE.captures(comparator) {
        let version = Partial::new(&found, 1);
        return span(version.lowest(), version.minor_end());
    }
    let Some(found) = WILDCARD.captures(comparator) else {
        return comparator.to_owned();
    };
    let (operator, version) = (&found[1], Partial::new(&found, 2));
    if version.patch.is_some() || (version.major.is_none() && version.minor.is_some()) {
        // A number after a wildcard is no range.
        return comparator.to_owned();
    }
    let below_all = "<0.0.0-0".to_owned();
    match (operator, version.major) {
        ("<" | ">", None) => below_all,
        (_, None) => String::new(),
        (">=", _) => version.lowest().unwrap_or_default(),
        ("<", _) => version.lowest().unwrap_or_default().replacen(">=", "<", 1),
        ("<=", _) => version.minor_end().unwrap_or_default(),
        (">", _) => version.minor_end().unwrap_or_default().replacen('<', ">=", 1),
        _ => span(version.lowest(), version.minor_end()),
    }
}

/// One comparison with a full version.
#[derive(Debug, Clone)]
struct Comparator {
    accepts: fn(Ordering) -> bool,
    version: Version,
}

fn parse_comparator(text: &str) -> Option<Comparator> {
    let operators: [(&str, fn(Ordering) -> bool); 5] =
        [(">=", Ordering::is_ge), ("<=", Ordering::is_le), (">", Ordering::is_gt), ("<", Ordering::is_lt), ("=", Ordering::is_eq)];
    let (accepts, version) = operators
        .into_iter()
        .find_map(|(operator, accepts)| Some((accepts, text.strip_prefix(operator)?)))
        .unwrap_or((Ordering::is_eq, text));
    Some(Comparator { accepts, version: parse_version(version)? })
}

/// The versions npm's strict `semver.parse` accepts, with an optional `v`.
fn parse_version(text: &str) -> Option<Version> {
    let text = text.trim();
    Version::parse(text.strip_prefix('v').unwrap_or(text)).ok()
}

/// A parsed npm range: comparator sets joined by `||`.
#[derive(Debug, Clone)]
pub struct NpmRange(Vec<Vec<Comparator>>);

impl NpmRange {
    /// Parse a range; `None` where npm throws.
    pub fn parse(text: &str) -> Option<Self> {
        let set = |alternative: &str| {
            let text = BUILD.replace_all(alternative.trim(), "");
            let text = hyphen(&text).unwrap_or_else(|| text.into_owned());
            let text = OPERATOR_SPACE.replace_all(&text, "$1");
            let plain: Vec<String> = text.split_whitespace().map(plain).collect();
            plain.join(" ").split_whitespace().map(parse_comparator).collect()
        };
        text.split("||").map(set).collect::<Option<_>>().map(Self)
    }

    /// Whether the range accepts the version, pre-releases included.
    pub fn satisfies(&self, version: &Version) -> bool {
        self.0.iter().any(|set| set.iter().all(|one| (one.accepts)(version.cmp_precedence(&one.version))))
    }
}

/// Whether the text is a valid npm range (`semver.validRange` is non-null).
pub fn valid_npm_range(text: &str) -> bool {
    NpmRange::parse(text).is_some()
}

/// npm `semver.satisfies(version, range, { includePrerelease: true })`.
pub fn satisfies_include_prerelease(version: &str, range: &str) -> bool {
    if range.trim().is_empty() {
        return false;
    }
    let Some(parsed_version) = parse_version(version) else {
        return false;
    };
    let Some(parsed_range) = NpmRange::parse(range) else {
        return false;
    };
    parsed_range.satisfies(&parsed_version)
}

/// npm `semver.gt`: strict precedence comparison of valid versions.
pub fn gt(left: &str, right: &str) -> bool {
    match (parse_version(left), parse_version(right)) {
        (Some(left), Some(right)) => left.cmp_precedence(&right) == Ordering::Greater,
        _ => false,
    }
}

/// npm `semver.valid`: whether the text is an exact valid version.
pub fn valid(text: &str) -> bool {
    parse_version(text).is_some()
}

/// npm `semver.prerelease`: None when the version has no prerelease tag.
pub fn has_prerelease(text: &str) -> bool {
    parse_version(text).is_some_and(|version| !version.pre.is_empty())
}

/// npm `semver.rcompare`: descending precedence comparator for sorting.
pub fn rcompare(left: &str, right: &str) -> Ordering {
    match (parse_version(left), parse_version(right)) {
        (Some(left), Some(right)) => right.cmp_precedence(&left),
        _ => left.cmp(right),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VERSIONS: [&str; 13] = [
        "0.2.0", "0.2.1-rc.2", "0.2.2", "0.3.0-alpha.1", "0.3.0-rc.4", "0.3.0", "0.3.1-0", "0.4.0-rc.1", "1.0.0-rc.1",
        "1.2.3", "2.0.0-0", "0.0.3", "0.0.3-rc.1",
    ];

    /// Answers of npm's `semver` 7.8.6 for the ranges published plugins use
    /// and the forms of the range grammar.
    #[test]
    fn ranges_accept_what_npm_accepts() {
        let cases: Vec<(String, bool, Vec<String>)> = serde_json::from_str(include_str!("npm_semver_cases.json")).unwrap();
        let wrong: Vec<_> = cases
            .iter()
            .flat_map(|(range, _, accepted)| VERSIONS.iter().map(move |version| (range, *version, accepted.iter().any(|v| v == version))))
            .filter(|(range, version, expected)| satisfies_include_prerelease(version, range) != *expected)
            .collect();
        let invalid: Vec<_> = cases.iter().filter(|(range, valid, _)| valid_npm_range(range) != *valid).collect();
        assert!(invalid.is_empty(), "{invalid:?}");
        assert!(cases.len() > 150 && wrong.is_empty(), "{} wrong: {wrong:#?}", wrong.len());
    }
}
