//! Plugin/runtime compatibility evaluation and profile-local exemptions.

use regex::Regex;
use semver::{Comparator, Op, Version, VersionReq};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Independent profile metadata; neither package manifests nor Cordis patches carry grants.
pub const PROFILE_COMPATIBILITY_FILENAME: &str = "compatibility.json";

fn package_name_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(?:@[a-z0-9][a-z0-9._-]*/)?[a-z0-9][a-z0-9._-]*$").unwrap())
}

/// Unmet dsh requirements and the exact plugin/runtime exemption decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCompatibility {
    pub name: String,
    pub version: String,
    pub runtime_version: String,
    /// Only requirements the running dsh version does not satisfy.
    pub requirements: BTreeMap<String, String>,
    pub exempted: bool,
}

fn object_of<'a>(value: &'a Value, field: &str) -> Result<&'a Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{field} must be an object"))
}

fn runtime_version_of(value: &str) -> Result<(), String> {
    if Version::parse(value).is_err() {
        return Err(format!(
            "Invalid dsh runtime version: {}; expected a semantic version",
            serde_json::to_string(value).unwrap_or_default()
        ));
    }
    Ok(())
}

fn identity_field(manifest: &Map<String, Value>, field: &str) -> Result<String, String> {
    match manifest.get(field).and_then(Value::as_str) {
        Some(value) if !value.trim().is_empty() => Ok(value.to_owned()),
        _ => Err(format!(
            "Plugin manifest {field} must be a non-empty string when dsh requirements are unmet"
        )),
    }
}

/// Numeric/partial endpoint of an npm hyphen range. A wildcard piece is the
/// same as an omitted piece in the npm range grammar.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EndpointPiece {
    Missing,
    Number(u64),
}

#[derive(Clone, Copy)]
struct HyphenEndpoint<'a> {
    major: EndpointPiece,
    minor: EndpointPiece,
    patch: EndpointPiece,
    prerelease: &'a str,
}

fn endpoint_piece(text: &str) -> Option<EndpointPiece> {
    if matches!(text, "*" | "x" | "X") {
        return Some(EndpointPiece::Missing);
    }
    if text.is_empty() || text.starts_with('0') && text.len() > 1 {
        return None;
    }
    text.parse::<u64>().ok().map(EndpointPiece::Number)
}

fn parse_hyphen_endpoint(input: &str) -> Option<HyphenEndpoint<'_>> {
    let input = input.strip_prefix('v').unwrap_or(input);
    let without_build = input.split_once('+').map_or(input, |(head, _)| head);
    let (core, prerelease) = without_build
        .split_once('-')
        .map_or((without_build, ""), |(head, pre)| (head, pre));
    let pieces = core.split('.').collect::<Vec<_>>();
    if pieces.len() > 3 {
        return None;
    }
    let mut values = [EndpointPiece::Missing; 3];
    for (index, piece) in pieces.iter().enumerate() {
        values[index] = endpoint_piece(piece)?;
    }
    // Wildcards are trailing in npm partial versions: `1.x.3` is invalid.
    if values[..2].iter().enumerate().any(|(index, piece)| {
        *piece == EndpointPiece::Missing && values[index + 1] != EndpointPiece::Missing
    }) {
        return None;
    }
    if !prerelease.is_empty() && !matches!(values[2], EndpointPiece::Number(_)) {
        return None;
    }
    Some(HyphenEndpoint {
        major: values[0],
        minor: values[1],
        patch: values[2],
        prerelease,
    })
}

fn endpoint_version(major: u64, minor: u64, patch: u64, prerelease: &str) -> String {
    if prerelease.is_empty() {
        format!("{major}.{minor}.{patch}")
    } else {
        format!("{major}.{minor}.{patch}-{prerelease}")
    }
}

/// Translate npm's inclusive hyphen form into the comparator intersection it
/// denotes. Partial endpoints follow node-semver's precision rules: omitted
/// lower pieces become zero, while omitted upper pieces make the next upper
/// version exclusive.
fn translate_hyphen_set(set: &str) -> Option<String> {
    let tokens = set.split_whitespace().collect::<Vec<_>>();
    if tokens.len() != 3 || tokens[1] != "-" {
        return None;
    }
    let lower = parse_hyphen_endpoint(tokens[0])?;
    let upper = parse_hyphen_endpoint(tokens[2])?;
    let mut comparators = Vec::new();
    if let EndpointPiece::Number(major) = lower.major {
        let minor = match lower.minor {
            EndpointPiece::Number(value) => value,
            EndpointPiece::Missing => 0,
        };
        let patch = match lower.patch {
            EndpointPiece::Number(value) => value,
            EndpointPiece::Missing => 0,
        };
        let lower_prerelease = if lower.prerelease.is_empty() {
            "0"
        } else {
            lower.prerelease
        };
        comparators.push(format!(
            ">={}",
            endpoint_version(major, minor, patch, lower_prerelease)
        ));
    }
    match (upper.major, upper.minor, upper.patch) {
        (EndpointPiece::Missing, _, _) => {}
        (EndpointPiece::Number(major), EndpointPiece::Missing, _) => {
            comparators.push(format!("<{}.0.0-0", major.checked_add(1)?));
        }
        (EndpointPiece::Number(major), EndpointPiece::Number(minor), EndpointPiece::Missing) => {
            comparators.push(format!("<{major}.{}.0-0", minor.checked_add(1)?));
        }
        (
            EndpointPiece::Number(major),
            EndpointPiece::Number(minor),
            EndpointPiece::Number(patch),
        ) => {
            if upper.prerelease.is_empty() {
                comparators.push(format!("<{major}.{minor}.{}-0", patch.checked_add(1)?));
            } else {
                comparators.push(format!(
                    "<={}",
                    endpoint_version(major, minor, patch, upper.prerelease)
                ));
            }
        }
    }
    if comparators.is_empty() {
        Some("*".to_owned())
    } else {
        Some(comparators.join(","))
    }
}

fn wildcard_only(partial: &str) -> bool {
    partial
        .split('.')
        .all(|piece| matches!(piece, "*" | "x" | "X"))
}

fn normalize_npm_comparator(token: &str) -> Option<String> {
    if token.contains(',') {
        return None;
    }
    let operators = [">=", "<=", ">", "<", "^", "~", "="];
    let (operator, partial) = operators
        .iter()
        .find_map(|operator| token.strip_prefix(operator).map(|rest| (*operator, rest)))
        .unwrap_or(("", token));
    if partial.is_empty() {
        return None;
    }
    let partial = partial.strip_prefix('v').unwrap_or(partial);
    if wildcard_only(partial) {
        return if operator.is_empty() || operator == "=" {
            Some("*".to_owned())
        } else {
            // node-semver gives operator-wildcard combinations special meanings.
            // Until those meanings are ported, fail closed rather than widening
            // a requirement beyond what the plugin declared.
            None
        };
    }
    let operator = if operator.is_empty() { "=" } else { operator };
    Some(format!("{operator}{partial}"))
}

/// Parse the npm range grammar used by package manifests. The Rust `semver`
/// crate implements Cargo requirements, whose bare versions are caret ranges
/// and whose comparator intersections are comma-only; npm bare versions are
/// exact/partial equality, whitespace means intersection, hyphen ranges are
/// inclusive, and `||` is a union. This adapter normalizes only that surface
/// grammar and leaves comparator evaluation to the maintained SemVer pieces.
fn parse_npm_range(range: &str) -> Option<Vec<VersionReq>> {
    let mut alternatives = Vec::new();
    for alternative in range.split("||") {
        let alternative = alternative.trim();
        if alternative.is_empty() {
            return None;
        }
        let normalized = if alternative.split_whitespace().nth(1) == Some("-") {
            translate_hyphen_set(alternative)?
        } else {
            let mut comparators = Vec::new();
            let tokens = alternative.split_whitespace().collect::<Vec<_>>();
            let mut index = 0;
            while index < tokens.len() {
                let mut token = tokens[index].to_owned();
                // node-semver permits whitespace between a comparator operator
                // and its partial version (`>= 1.2.3`). Commas remain invalid
                // input; the comma join below is only the Rust crate's sparse
                // intersection syntax.
                if matches!(token.as_str(), ">=" | "<=" | ">" | "<" | "^" | "~" | "=") {
                    index += 1;
                    if index == tokens.len() {
                        return None;
                    }
                    token.push_str(tokens[index]);
                }
                comparators.push(normalize_npm_comparator(&token)?);
                index += 1;
            }
            if comparators.is_empty() {
                "*".to_owned()
            } else {
                comparators.join(",")
            }
        };
        alternatives.push(VersionReq::parse(&normalized).ok()?);
    }
    Some(alternatives)
}

/// Comparator ordering without the Cargo/crate-prerelease admission gate.
/// npm's `includePrerelease` option preserves ordinary precedence ordering but
/// does not reject a prerelease merely because the range has no prerelease
/// comparator. The `semver` crate keeps its range expansion logic private, so
/// this mirrors the documented comparator operations over its public fields.
#[derive(Clone, Debug, PartialEq, Eq)]
enum VersionBound {
    Unbounded,
    Inclusive(Version),
    Exclusive(Version),
}

impl VersionBound {
    fn admits_lower(&self, version: &Version) -> bool {
        match self {
            Self::Unbounded => true,
            Self::Inclusive(bound) => version.cmp_precedence(bound) != std::cmp::Ordering::Less,
            Self::Exclusive(bound) => version.cmp_precedence(bound) == std::cmp::Ordering::Greater,
        }
    }

    fn admits_upper(&self, version: &Version) -> bool {
        match self {
            Self::Unbounded => true,
            Self::Inclusive(bound) => version.cmp_precedence(bound) != std::cmp::Ordering::Greater,
            Self::Exclusive(bound) => version.cmp_precedence(bound) == std::cmp::Ordering::Less,
        }
    }
}

fn comparator_version(
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: &semver::Prerelease,
) -> Version {
    Version {
        major,
        minor,
        patch,
        pre: prerelease.clone(),
        build: semver::BuildMetadata::EMPTY,
    }
}

fn zero_filled_comparator_version(comparator: &Comparator) -> Version {
    let prerelease = if comparator.patch.is_some() {
        comparator.pre.clone()
    } else {
        semver_zero_prerelease()
    };
    comparator_version(
        comparator.major,
        comparator.minor.unwrap_or(0),
        comparator.patch.unwrap_or(0),
        &prerelease,
    )
}

fn incremented_version_with_prerelease(
    major: u64,
    minor: u64,
    patch: u64,
    piece: usize,
    prerelease: &semver::Prerelease,
) -> Option<Version> {
    let (major, minor, patch) = match piece {
        0 => (major.checked_add(1)?, 0, 0),
        1 => (major, minor.checked_add(1)?, 0),
        _ => (major, minor, patch.checked_add(1)?),
    };
    Some(comparator_version(major, minor, patch, prerelease))
}

fn semver_zero_prerelease() -> semver::Prerelease {
    semver::Prerelease::new("0").expect("numeric zero is a valid prerelease")
}

fn incremented_range_version(major: u64, minor: u64, patch: u64, piece: usize) -> Option<Version> {
    incremented_version_with_prerelease(major, minor, patch, piece, &semver_zero_prerelease())
}

fn partial_lower_bound(comparator: &Comparator) -> VersionBound {
    VersionBound::Inclusive(comparator_version(
        comparator.major,
        comparator.minor.unwrap_or(0),
        comparator.patch.unwrap_or(0),
        &semver_zero_prerelease(),
    ))
}

fn lower_bound_at_base(comparator: &Comparator, inclusive: bool) -> VersionBound {
    let version = zero_filled_comparator_version(comparator);
    if inclusive {
        VersionBound::Inclusive(version)
    } else {
        VersionBound::Exclusive(version)
    }
}

fn partial_upper_bound(comparator: &Comparator) -> Option<VersionBound> {
    if comparator.minor.is_none() {
        return incremented_range_version(comparator.major, 0, 0, 0).map(VersionBound::Exclusive);
    }
    if comparator.patch.is_none() {
        return incremented_range_version(comparator.major, comparator.minor?, 0, 1)
            .map(VersionBound::Exclusive);
    }
    incremented_range_version(comparator.major, comparator.minor?, comparator.patch?, 2)
        .map(VersionBound::Exclusive)
}

/// Evaluate one npm comparator by expanding it to its ordinary SemVer lower
/// and upper boundaries. Cargo's comparator operations fold wildcard admission
/// and exact prerelease equality into one primitive, which is correct for
/// Cargo but not for npm partial versions: npm `1.2.x` and `~1.2` are ranges,
/// not equality with empty prerelease metadata.
fn comparator_order_matches(comparator: &Comparator, version: &Version) -> bool {
    if comparator.major == 0 && comparator.minor.is_none() && matches!(comparator.op, Op::Wildcard)
    {
        return true;
    }
    let (lower, upper) = match comparator.op {
        Op::Exact | Op::Wildcard => {
            if comparator.patch.is_some() {
                // A full exact comparator is equality, including its prerelease
                // identifiers and ignoring build metadata as SemVer requires.
                return version.major == comparator.major
                    && version.minor == comparator.minor.unwrap_or(0)
                    && version.patch == comparator.patch.unwrap_or(0)
                    && version.pre == comparator.pre;
            }
            (
                partial_lower_bound(comparator),
                match partial_upper_bound(comparator) {
                    Some(bound) => bound,
                    None => return false,
                },
            )
        }
        Op::Tilde => {
            if comparator.minor.is_none() {
                (
                    partial_lower_bound(comparator),
                    match incremented_range_version(comparator.major, 0, 0, 0) {
                        Some(version) => VersionBound::Exclusive(version),
                        None => return false,
                    },
                )
            } else {
                (
                    if comparator.patch.is_some() {
                        lower_bound_at_base(comparator, true)
                    } else {
                        partial_lower_bound(comparator)
                    },
                    match incremented_range_version(
                        comparator.major,
                        comparator.minor.unwrap_or(0),
                        0,
                        1,
                    ) {
                        Some(version) => VersionBound::Exclusive(version),
                        None => return false,
                    },
                )
            }
        }
        Op::Caret => {
            let upper = if comparator.minor.is_none() {
                incremented_range_version(comparator.major, 0, 0, 0)
            } else if comparator.major > 0 {
                incremented_range_version(comparator.major, 0, 0, 0)
            } else {
                let minor = comparator.minor.unwrap_or(0);
                if minor > 0 {
                    incremented_range_version(0, minor, 0, 1)
                } else if comparator.patch.is_none() {
                    incremented_range_version(0, 0, 0, 1)
                } else {
                    incremented_range_version(0, 0, comparator.patch.unwrap_or(0), 2)
                }
            };
            (
                if comparator.patch.is_some() {
                    lower_bound_at_base(comparator, true)
                } else {
                    partial_lower_bound(comparator)
                },
                match upper {
                    Some(version) => VersionBound::Exclusive(version),
                    None => return false,
                },
            )
        }
        Op::Greater => {
            let lower = if comparator.patch.is_some() {
                lower_bound_at_base(comparator, false)
            } else {
                match partial_upper_bound(comparator) {
                    Some(VersionBound::Exclusive(version)) => VersionBound::Inclusive(version),
                    Some(VersionBound::Unbounded) => VersionBound::Unbounded,
                    _ => return false,
                }
            };
            (lower, VersionBound::Unbounded)
        }
        Op::GreaterEq => (
            lower_bound_at_base(comparator, true),
            VersionBound::Unbounded,
        ),
        Op::Less => (
            VersionBound::Unbounded,
            if comparator.patch.is_some() {
                VersionBound::Exclusive(zero_filled_comparator_version(comparator))
            } else {
                VersionBound::Exclusive(zero_filled_comparator_version(comparator))
            },
        ),
        Op::LessEq => {
            if comparator.patch.is_some() {
                (
                    VersionBound::Unbounded,
                    VersionBound::Inclusive(zero_filled_comparator_version(comparator)),
                )
            } else {
                (
                    VersionBound::Unbounded,
                    match partial_upper_bound(comparator) {
                        Some(bound) => bound,
                        None => return false,
                    },
                )
            }
        }
        // `Op` is non-exhaustive. A future operator has no npm meaning in this
        // adapter, so fail closed rather than widening a compatibility grant.
        _ => return false,
    };
    lower.admits_lower(version) && upper.admits_upper(version)
}

fn requirement_matches_include_prerelease(requirement: &VersionReq, version: &Version) -> bool {
    requirement
        .comparators
        .iter()
        .all(|comparator| comparator_order_matches(comparator, version))
}

fn satisfies(runtime_version: &str, range: &str) -> bool {
    if range.trim().is_empty() {
        return false;
    }
    let Ok(version) = Version::parse(runtime_version) else {
        return false;
    };
    let Some(alternatives) = parse_npm_range(range) else {
        return false;
    };
    alternatives
        .iter()
        .any(|requirement| requirement_matches_include_prerelease(requirement, &version))
}

fn unmet_requirements(
    fields: &Map<String, Value>,
    runtime_version: &str,
) -> Result<BTreeMap<String, String>, String> {
    if let Some(engines_value) = fields.get("engines") {
        let engines = object_of(engines_value, "Plugin manifest engines")?;
        if let Some(range_value) = engines.get("dsh") {
            let Some(range) = range_value.as_str() else {
                return Err("Plugin manifest engines.dsh must be a string".into());
            };
            return Ok(if satisfies(runtime_version, range) {
                BTreeMap::new()
            } else {
                [("engines.dsh".to_owned(), range.to_owned())]
                    .into_iter()
                    .collect()
            });
        }
    }
    let Some(peer_value) = fields.get("peerDependencies") else {
        return Ok(BTreeMap::new());
    };
    let dependencies = object_of(peer_value, "Plugin manifest peerDependencies")?;
    let mut unmet = BTreeMap::new();
    for (name, range_value) in dependencies {
        let Some(range) = range_value.as_str() else {
            return Err(format!(
                "Plugin manifest peerDependencies[{}] must be a string",
                serde_json::to_string(name).unwrap_or_default()
            ));
        };
        if name != "@deepseek-ai/dsh" && !name.starts_with("@deepseek-ai/dsh-") {
            continue;
        }
        let requirement = if matches!(range, "workspace:^" | "workspace:~" | "workspace:*") {
            runtime_version
        } else {
            range
        };
        if !satisfies(runtime_version, requirement) {
            unmet.insert(name.clone(), range.to_owned());
        }
    }
    Ok(unmet)
}

/// Check plugin dsh requirements against the runtime. An own `engines.dsh`
/// range decides alone; otherwise every `@deepseek-ai/dsh*` peer must match.
pub fn evaluate_plugin_compatibility(
    manifest: &Value,
    exemptions: &BTreeMap<String, Vec<String>>,
    runtime_version: &str,
) -> Result<Option<PluginCompatibility>, String> {
    runtime_version_of(runtime_version)?;
    let fields = object_of(manifest, "Plugin manifest")?;
    let requirements = unmet_requirements(fields, runtime_version)?;
    if requirements.is_empty() {
        return Ok(None);
    }
    let name = identity_field(fields, "name")?;
    let version = identity_field(fields, "version")?;
    let key = format!("{name}@{version}");
    let exempted = exemptions
        .get(&key)
        .is_some_and(|versions| versions.iter().any(|v| v == runtime_version));
    Ok(Some(PluginCompatibility {
        name,
        version,
        runtime_version: runtime_version.to_owned(),
        requirements,
        exempted,
    }))
}

/// English diagnostic used by logs and stderr.
pub fn plugin_compatibility_warning(issue: &PluginCompatibility) -> String {
    let key = format!("{}@{}", issue.name, issue.version);
    format!(
        "Plugin {key} is incompatible with dsh {}: requirements {}. Running it may cause crashes or data loss. Update the plugin or install a plugin version compatible with this dsh runtime. To accept this risk explicitly, grant the exact-version exemption for {key} on dsh {} with `dsh plugin allow-version` or the plugin manager, then retry the installation or restart dsh. Exact-version exemption: {}.",
        issue.runtime_version,
        serde_json::to_string(&issue.requirements).unwrap_or_else(|_| "{}".into()),
        issue.runtime_version,
        if issue.exempted {
            "active"
        } else {
            "not active"
        }
    )
}

/// Whether an exemption names a canonical exact SemVer, including build metadata.
pub fn is_exact_plugin_version(value: &str) -> bool {
    Version::parse(value).is_ok_and(|version| version.to_string() == value)
}

/// Validate one explicit exemption without granting it.
pub fn validate_plugin_version_exemption(
    package_version: &str,
    runtime_version: &str,
) -> Result<(), String> {
    let separator = package_version.rfind('@');
    let valid = separator.is_some_and(|separator| {
        separator > 0
            && package_name_regex().is_match(&package_version[..separator])
            && is_exact_plugin_version(&package_version[separator + 1..])
            && is_exact_plugin_version(runtime_version)
    });
    if valid {
        Ok(())
    } else {
        Err("Version exemptions require an exact npm package-name@version and an exact DSH runtime version".into())
    }
}

/// What one profile's compatibility file currently authorizes, and what is wrong with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileCompatibility {
    pub exemptions: BTreeMap<String, Vec<String>>,
    pub warnings: Vec<String>,
    /// Whether writing would not discard rejected content.
    pub rewritable: bool,
}

fn compatibility_path(profile_dir: &Path) -> PathBuf {
    profile_dir.join(PROFILE_COMPATIBILITY_FILENAME)
}

/// Read the profile's independent compatibility file without loading plugins.
/// Bad files authorize nothing and are reported rather than failing boot.
pub fn read_profile_compatibility(profile_dir: &Path) -> ProfileCompatibility {
    let filename = compatibility_path(profile_dir);
    let unreadable = |reason: String| ProfileCompatibility {
        exemptions: BTreeMap::new(),
        warnings: vec![format!(
            "{} {reason}; treating the profile as having no exemptions",
            filename.display()
        )],
        rewritable: false,
    };
    let text = match fs::read_to_string(&filename) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return ProfileCompatibility {
                exemptions: BTreeMap::new(),
                warnings: Vec::new(),
                rewritable: true,
            };
        }
        Err(error) => return unreadable(format!("cannot be read ({error})")),
    };
    let value: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => return unreadable(format!("is not valid JSON ({error})")),
    };
    let Some(records) = value.as_object() else {
        return unreadable("must map exact package@version keys to DSH version lists".into());
    };
    let mut exemptions = BTreeMap::new();
    let mut warnings = Vec::new();
    for (key, versions) in records {
        let separator = key.rfind('@');
        let valid_key = separator.is_some_and(|separator| {
            separator > 0
                && package_name_regex().is_match(&key[..separator])
                && is_exact_plugin_version(&key[separator + 1..])
        });
        if !valid_key {
            warnings.push(format!(
                "{}: {} is not an exact package-name@version key; the record is ignored",
                filename.display(),
                serde_json::to_string(key).unwrap_or_default()
            ));
            continue;
        }
        let valid_versions = versions.as_array().is_some_and(|versions| {
            versions
                .iter()
                .all(|version| version.as_str().is_some_and(is_exact_plugin_version))
        });
        if !valid_versions {
            warnings.push(format!(
                "{}: {key} must contain a list of exact DSH versions; the record is ignored",
                filename.display()
            ));
            continue;
        }
        exemptions.insert(
            key.clone(),
            versions
                .as_array()
                .unwrap_or(&Vec::new())
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
        );
    }
    ProfileCompatibility {
        exemptions,
        rewritable: warnings.is_empty(),
        warnings,
    }
}

pub fn read_profile_version_exemptions(profile_dir: &Path) -> BTreeMap<String, Vec<String>> {
    read_profile_compatibility(profile_dir).exemptions
}

fn write_file_atomic_0600(path: &Path, content: &str) -> std::io::Result<()> {
    let temp = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temp, content)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&temp, fs::Permissions::from_mode(0o600))?;
    }
    fs::rename(&temp, path)?;
    Ok(())
}

/// Persist one informed grant or revocation. The caller supplies the current
/// runtime explicitly so tests and embedders do not depend on package layout.
pub fn set_profile_version_exemption(
    profile_dir: &Path,
    package_version: &str,
    runtime_version: &str,
    enabled: bool,
    accept_risk: bool,
    current_runtime_version: &str,
) -> Result<(), String> {
    validate_plugin_version_exemption(package_version, runtime_version)?;
    if enabled && !accept_risk {
        return Err("Incompatible plugins may cause crashes or data loss. To grant this exact-version exemption, explicitly acknowledge the risk with --accept-risk (acceptRisk: true).".into());
    }
    if enabled && runtime_version != current_runtime_version {
        return Err(format!(
            "Cannot approve DSH {runtime_version}: this application runs DSH {current_runtime_version}. Use --dsh-version {current_runtime_version}."
        ));
    }
    fs::create_dir_all(profile_dir).map_err(|e| e.to_string())?;
    let filename = compatibility_path(profile_dir);
    let current = read_profile_compatibility(profile_dir);
    if !current.rewritable {
        return Err(format!(
            "{PROFILE_COMPATIBILITY_FILENAME} must be repaired before exemptions change:\n{}",
            current.warnings.join("\n")
        ));
    }
    let mut exemptions = current.exemptions;
    if enabled {
        let mut versions: BTreeSet<String> = exemptions
            .get(package_version)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .collect();
        versions.insert(runtime_version.to_owned());
        exemptions.insert(package_version.to_owned(), versions.into_iter().collect());
    } else {
        let retained: Vec<String> = exemptions
            .get(package_version)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|version| version != runtime_version)
            .collect();
        if retained.is_empty() {
            exemptions.remove(package_version);
        } else {
            exemptions.insert(package_version.to_owned(), retained);
        }
    }
    let text = format!(
        "{}\n",
        serde_json::to_string_pretty(&exemptions).map_err(|e| e.to_string())?
    );
    write_file_atomic_0600(&filename, &text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_versions_are_canonical() {
        assert!(is_exact_plugin_version("1.2.3"));
        assert!(is_exact_plugin_version("1.2.3-alpha.1+build.7"));
        assert!(!is_exact_plugin_version("v1.2.3"));
        assert!(!is_exact_plugin_version("1.2"));
        assert!(!is_exact_plugin_version(" 1.2.3"));
    }

    #[test]
    fn engines_dsh_decides_alone() {
        let manifest = json!({"name":"x","version":"1.0.0","engines":{"dsh":"^1.0.0"},"peerDependencies":{"@deepseek-ai/dsh":"^99.0.0"}});
        assert!(
            evaluate_plugin_compatibility(&manifest, &BTreeMap::new(), "1.2.0")
                .unwrap()
                .is_none()
        );
        let issue = evaluate_plugin_compatibility(&manifest, &BTreeMap::new(), "2.0.0")
            .unwrap()
            .unwrap();
        assert_eq!(issue.requirements["engines.dsh"], "^1.0.0");
    }

    #[test]
    fn validates_exemption_identity() {
        assert!(validate_plugin_version_exemption("@scope/x@1.2.3", "0.1.0").is_ok());
        assert!(validate_plugin_version_exemption("@scope/x@^1.2.3", "0.1.0").is_err());
        assert!(validate_plugin_version_exemption("x", "0.1.0").is_err());
    }

    #[test]
    fn npm_ranges_include_prereleases_as_the_oracle_does() {
        for range in [
            "*",
            "^0.1.0",
            "~0.1.0",
            ">=0.1.0 <0.2.0",
            "0.1.x",
            "0.1.0 - 0.1.9",
            "^0.2.0 || ^0.1.0",
            "0.1.7-alpha.1",
        ] {
            assert!(satisfies("0.1.7-alpha.1", range), "{range}");
        }
        for range in [
            "^0.2.0",
            ">=0.1.7",
            "broken",
            "",
            "workspace:>=0.2.0",
            ">=0.1.0,<0.2.0",
        ] {
            assert!(!satisfies("0.1.7-alpha.1", range), "{range}");
        }
    }

    #[test]
    fn npm_bare_versions_are_exact_or_partial_not_caret() {
        assert!(satisfies("0.1.7", "0.1.7"));
        assert!(!satisfies("0.1.8", "0.1.7"));
        assert!(satisfies("0.1.8", "0.1"));
        assert!(!satisfies("0.2.0", "0.1"));
        assert!(!satisfies("0.1.7-alpha.1", "0.1.7"));
    }

    #[test]
    fn npm_prerelease_order_still_applies_inside_comparators() {
        assert!(satisfies("0.1.7-alpha.1", "<0.1.7"));
        assert!(!satisfies("0.1.7", "<0.1.7"));
        assert!(!satisfies("0.1.0-alpha.1", "^0.1.0"));
        assert!(satisfies("0.1.0-alpha.1", ">=0.1.0-alpha.0 <0.1.0"));
        // node-semver's partial/xRange expansion uses the -0 prerelease
        // sentinel at both endpoints. These cases lock that behavior rather
        // than Cargo's bare-caret interpretation.
        assert!(satisfies("0.1.0-alpha.1", "0.1.x"));
        assert!(!satisfies("0.2.0-alpha.1", "^0.1.0"));
        assert!(satisfies("2.0.0-alpha.1", ">1"));
        assert!(!satisfies("2.0.0-alpha.1", "<2"));
    }

    #[test]
    fn npm_hyphen_partial_endpoints_expand_by_precision() {
        assert!(satisfies("1.2.0", "1.2 - 2.3.4"));
        assert!(satisfies("2.3.4", "1.2.3 - 2.3.4"));
        assert!(satisfies("2.3.9", "1.2.3 - 2.3"));
        assert!(!satisfies("2.4.0", "1.2.3 - 2.3"));
        assert!(satisfies("2.99.0", "1.2.3 - 2"));
        assert!(!satisfies("3.0.0", "1.2.3 - 2"));
    }

    #[test]
    fn compatibility_evaluation_accepts_alpha_runtime_for_supported_peer_range() {
        let manifest = json!({
            "name":"@example/plugin",
            "version":"2.0.0",
            "peerDependencies":{"@deepseek-ai/dsh":"^0.1.0"}
        });
        assert!(
            evaluate_plugin_compatibility(&manifest, &BTreeMap::new(), "0.1.7-alpha.1")
                .unwrap()
                .is_none()
        );
    }
}
