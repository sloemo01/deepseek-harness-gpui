//! Migration unit `u005b` for `packages/credentials/credentials-local`.
//!
//! File-backed credential store over `.credentials.yaml`, with exact document
//! validation, precedence, owner-only permission enforcement, serialized
//! read-modify-write, atomic replacement, cooperative cross-process exclusion,
//! environment/.env fallback, and explicit reload/publication semantics.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dsh_credentials_credentials::units::u007a::{
    CredentialInfo, CredentialKey, CredentialMutation, CredentialProvider, CredentialRecord,
    CredentialRecordEntry, CredentialRecordInfo, CredentialRef, ResolvedCredential, credential_ref,
    is_credential_ref_name, parse_credential_key,
};
use dsh_prelude::async_trait;
use dsh_prelude::serde::{Deserialize, Serialize};
use dsh_prelude::serde_json::{Map, Value};
use rowan::ast::AstNode as _;
use tokio::sync::{Mutex, broadcast};
use yaml_edit::{Mapping, ScalarValue, YamlFile};
use yaml_rust2::{Yaml, YamlLoader};

pub const CREDENTIALS_FILENAME: &str = ".credentials.yaml";
#[cfg(windows)]
#[path = "dpapi.rs"]
mod dpapi;
pub const DOCUMENT_VERSION: u64 = 1;
pub const DOCUMENT_LOCK_WAIT_MS: u64 = 30_000;
const GROUP_OTHER_BITS: u32 = 0o077;

/// Plugin config: file location and hot-reload behavior.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dsh_home: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debounce_ms: Option<u64>,
}

/// Fully resolved provider parameters; defaulting happens explicitly here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSpec {
    pub filename: PathBuf,
    pub watch: bool,
    pub debounce_ms: u64,
}

pub fn resolve_dsh_home(configured: Option<&str>) -> PathBuf {
    if let Some(value) = configured.filter(|value| !value.is_empty()) {
        return PathBuf::from(value);
    }
    if let Some(value) = std::env::var_os("DSH_HOME").filter(|value| !value.is_empty()) {
        return PathBuf::from(value);
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".dsh")
}

pub fn resolve_spec(config: &Config) -> ResolvedSpec {
    let filename = config
        .path
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(|| resolve_dsh_home(config.dsh_home.as_deref()).join(CREDENTIALS_FILENAME));
    #[cfg(windows)]
    let filename = if std::env::var_os("DSH_WINDOWS_PROTECT_CREDENTIALS").as_deref()
        == Some(std::ffi::OsStr::new("1"))
        && !dpapi::protected_path(&filename)
    {
        filename.with_added_extension(dpapi::EXTENSION)
    } else {
        filename
    };
    ResolvedSpec {
        filename: absolutize(&filename),
        watch: config.watch.unwrap_or(true),
        debounce_ms: config.debounce_ms.unwrap_or(100),
    }
}

fn absolutize(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    }
}

/// One parsed credentials document.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CredentialsDocument {
    pub refs: BTreeMap<String, String>,
    pub records: BTreeMap<String, CredentialRecord>,
    pub ignored_keys: Vec<String>,
    /// Foreign top-level values retained across rewrites. They resolve nothing.
    pub foreign: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct CredentialsLocalError(pub String);

type LocalResult<T> = Result<T, CredentialsLocalError>;

fn error(message: impl Into<String>) -> CredentialsLocalError {
    CredentialsLocalError(message.into())
}

fn yaml_to_json(value: &Yaml, where_: &str) -> LocalResult<Value> {
    match value {
        Yaml::Null => Ok(Value::Null),
        Yaml::Boolean(value) => Ok(Value::Bool(*value)),
        Yaml::Integer(value) => Ok(Value::Number((*value).into())),
        Yaml::Real(value) => {
            let number = value.parse::<f64>().map_err(|_| {
                error(format!(
                    "credentials-local: {where_} holds a number JSON cannot represent"
                ))
            })?;
            if !number.is_finite() {
                return Err(error(format!(
                    "credentials-local: {where_} holds a non-finite number"
                )));
            }
            dsh_prelude::serde_json::Number::from_f64(number)
                .map(Value::Number)
                .ok_or_else(|| {
                    error(format!(
                        "credentials-local: {where_} holds a non-finite number"
                    ))
                })
        }
        Yaml::String(value) => Ok(Value::String(value.clone())),
        Yaml::Array(values) => values
            .iter()
            .map(|item| yaml_to_json(item, where_))
            .collect::<LocalResult<Vec<_>>>()
            .map(Value::Array),
        Yaml::Hash(hash) => {
            let mut object = Map::new();
            for (key, item) in hash {
                let Yaml::String(key) = key else {
                    return Err(error(format!(
                        "credentials-local: {where_} holds a non-string mapping key"
                    )));
                };
                if object.contains_key(key) {
                    return Err(error(format!(
                        "credentials-local: {where_} holds a duplicate key"
                    )));
                }
                object.insert(key.clone(), yaml_to_json(item, where_)?);
            }
            Ok(Value::Object(object))
        }
        Yaml::Alias(_) | Yaml::BadValue => Err(error(format!(
            "credentials-local: {where_} holds a value JSON cannot represent"
        ))),
    }
}

fn hash_to_json_map(
    yaml: &Yaml,
    filename: &str,
    section: &str,
) -> LocalResult<BTreeMap<String, Value>> {
    match yaml {
        Yaml::Null | Yaml::BadValue => Ok(BTreeMap::new()),
        Yaml::Hash(hash) => {
            let mut map = BTreeMap::new();
            for (key, value) in hash {
                let Yaml::String(key) = key else {
                    return Err(error(format!(
                        "credentials-local: \"{section}\" in {filename} must be a mapping"
                    )));
                };
                let json = yaml_to_json(value, &format!("\"{section}\" in {filename}"))?;
                map.insert(key.clone(), json);
            }
            Ok(map)
        }
        _ => Err(error(format!(
            "credentials-local: \"{section}\" in {filename} must be a mapping"
        ))),
    }
}

fn parse_refs(section: Option<&Yaml>, filename: &str) -> LocalResult<BTreeMap<String, String>> {
    let Some(section) = section else {
        return Ok(BTreeMap::new());
    };
    let entries = hash_to_json_map(section, filename, "refs")?;
    let mut refs = BTreeMap::new();
    for (key, value) in entries {
        credential_ref(&key).map_err(|err| error(err.to_string()))?;
        let Value::String(value) = value else {
            return Err(error(format!(
                "credentials-local: the value for \"{key}\" in {filename} must be a string"
            )));
        };
        if value.is_empty() {
            return Err(error(format!(
                "credentials-local: the value for \"{key}\" in {filename} is empty; remove the key instead"
            )));
        }
        refs.insert(key, value);
    }
    Ok(refs)
}

fn parse_record(key: &str, value: Value, filename: &str) -> LocalResult<CredentialRecord> {
    let Value::Object(fields) = value else {
        return Err(error(format!(
            "credentials-local: record \"{key}\" in {filename} must be a mapping"
        )));
    };
    let kind = fields.get("kind");
    match kind.and_then(Value::as_str) {
        Some("api-key") => {
            for field in fields.keys() {
                if !matches!(field.as_str(), "kind" | "key" | "env") {
                    return Err(error(format!(
                        "credentials-local: record \"{key}\" in {filename} has unknown field \"{field}\""
                    )));
                }
            }
            let key_value = match fields.get("key") {
                None | Some(Value::Null) => None,
                Some(Value::String(value)) if !value.is_empty() => Some(value.clone()),
                _ => {
                    return Err(error(format!(
                        "credentials-local: record \"{key}\" in {filename} has a non-string or empty key"
                    )));
                }
            };
            let env = match fields.get("env") {
                None | Some(Value::Null) => None,
                Some(Value::Object(values)) => {
                    let mut env = BTreeMap::new();
                    for (name, value) in values {
                        credential_ref(name).map_err(|err| error(err.to_string()))?;
                        let Value::String(value) = value else {
                            return Err(error(format!(
                                "credentials-local: record \"{key}\" env \"{name}\" in {filename} must be a non-empty string"
                            )));
                        };
                        if value.is_empty() {
                            return Err(error(format!(
                                "credentials-local: record \"{key}\" env \"{name}\" in {filename} must be a non-empty string"
                            )));
                        }
                        env.insert(name.clone(), value.clone());
                    }
                    Some(env)
                }
                _ => {
                    return Err(error(format!(
                        "credentials-local: record \"{key}\" in {filename} has a non-mapping env"
                    )));
                }
            };
            Ok(CredentialRecord::ApiKey {
                key: key_value,
                env,
            })
        }
        Some("grant") => {
            for field in fields.keys() {
                if !matches!(field.as_str(), "kind" | "payload") {
                    return Err(error(format!(
                        "credentials-local: record \"{key}\" in {filename} has unknown field \"{field}\""
                    )));
                }
            }
            let payload = fields.get("payload").cloned().ok_or_else(|| {
                error(format!(
                    "credentials-local: record \"{key}\" in {filename} has no payload"
                ))
            })?;
            // serde_json values are already finite and acyclic, so the
            // oracle's JSON-round-trip payload validation is inherent here.
            Ok(CredentialRecord::Grant { payload })
        }
        None => Err(error(format!(
            "credentials-local: record \"{key}\" in {filename} has no kind"
        ))),
        Some(other) => Err(error(format!(
            "credentials-local: record \"{key}\" in {filename} has unknown kind {}",
            dsh_prelude::serde_json::to_string(other).unwrap_or_default()
        ))),
    }
}

fn parse_records(
    section: Option<&Yaml>,
    filename: &str,
) -> LocalResult<BTreeMap<String, CredentialRecord>> {
    let Some(section) = section else {
        return Ok(BTreeMap::new());
    };
    let entries = hash_to_json_map(section, filename, "records")?;
    let mut records = BTreeMap::new();
    for (key, value) in entries {
        parse_credential_key(&key).map_err(|err| error(err.to_string()))?;
        records.insert(key.clone(), parse_record(&key, value, filename)?);
    }
    Ok(records)
}

/// Parse one credentials document with strict entry validation. Unknown
/// top-level keys are retained as foreign content but resolve nothing.
pub fn parse_credentials_document(text: &str, filename: &str) -> LocalResult<CredentialsDocument> {
    let documents = YamlLoader::load_from_str(text).map_err(|scan| {
        // Never include parser snippets: this document contains secrets.
        error(format!("credentials-local: invalid document at {filename}: YAML scan error at line {}, column {}", scan.marker().line(), scan.marker().col()))
    })?;
    if documents.len() > 1 {
        return Err(error(format!(
            "credentials-local: invalid document at {filename}: multiple documents"
        )));
    }
    let root = documents.first().cloned().unwrap_or(Yaml::Null);
    let Yaml::Hash(root_hash) = root else {
        if matches!(root, Yaml::Null | Yaml::BadValue) {
            return Ok(CredentialsDocument::default());
        }
        return Err(error(format!(
            "credentials-local: {filename} must be a mapping"
        )));
    };
    if root_hash.is_empty() {
        return Ok(CredentialsDocument::default());
    }
    let mut top = BTreeMap::new();
    for (key, value) in &root_hash {
        let Yaml::String(key) = key else {
            return Err(error(format!(
                "credentials-local: {filename} must be a mapping"
            )));
        };
        top.insert(key.clone(), value.clone());
    }
    if !top.contains_key("version") {
        let count = top.len();
        return Err(error(format!(
            "credentials-local: {filename} uses the pre-release flat layout. Add `version: {DOCUMENT_VERSION}` and nest the existing {count} {} under `refs:`. No values need to change.",
            if count == 1 { "entry" } else { "entries" },
        )));
    }
    let version = yaml_to_json(&top["version"], "version")?;
    if version != DOCUMENT_VERSION {
        return Err(error(format!(
            "credentials-local: {filename} declares version {}; this build reads version {DOCUMENT_VERSION}",
            dsh_prelude::serde_json::to_string(&version).unwrap_or_default(),
        )));
    }
    let refs = parse_refs(top.get("refs"), filename)?;
    let records = parse_records(top.get("records"), filename)?;
    let mut foreign = BTreeMap::new();
    let mut ignored_keys = Vec::new();
    for (key, value) in &top {
        if matches!(key.as_str(), "version" | "refs" | "records") {
            continue;
        }
        ignored_keys.push(key.clone());
        foreign.insert(
            key.clone(),
            yaml_to_json(value, &format!("top-level key \"{key}\""))?,
        );
    }
    Ok(CredentialsDocument {
        refs,
        records,
        ignored_keys,
        foreign,
    })
}

/// Render the version-1 layout for a recognized pre-release flat document.
pub fn render_flat_layout_migration(text: &str) -> Option<String> {
    if text
        .lines()
        .any(|line| line.starts_with('%') || line.starts_with("---") || line.starts_with("..."))
    {
        return None;
    }
    let documents = YamlLoader::load_from_str(text).ok()?;
    let [document] = documents.as_slice() else {
        return None;
    };
    let Yaml::Hash(hash) = document else {
        return None;
    };
    if hash.is_empty() {
        return None;
    }
    for (key, value) in hash {
        let Yaml::String(key) = key else { return None };
        if key == "version" || !is_credential_ref_name(key) {
            return None;
        }
        let Yaml::String(value) = value else {
            return None;
        };
        if value.is_empty() {
            return None;
        }
    }
    let body = text
        .split('\n')
        .map(|line| {
            if line.is_empty() {
                String::new()
            } else {
                format!("  {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    Some(format!(
        "version: {DOCUMENT_VERSION}\nrefs:\n{body}{}",
        if text.ends_with('\n') { "" } else { "\n" }
    ))
}

/// Keep the provider identifier and five leading/four trailing key code points
/// only when at least eight code points stay hidden; otherwise mask all.
pub fn mask_credential(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    let provider_end = chars
        .iter()
        .position(|ch| *ch == '-' || *ch == '_')
        .map(|index| index + 1)
        .unwrap_or(0);
    let hidden = chars.len().saturating_sub(provider_end + 5 + 4);
    if hidden < 8 {
        "•".repeat(chars.len())
    } else {
        format!(
            "{}{}{}",
            chars[..provider_end + 5].iter().collect::<String>(),
            "•".repeat(hidden),
            chars[chars.len() - 4..].iter().collect::<String>()
        )
    }
}

/// One credential-owned edit rendered into the otherwise untouched YAML text.
#[derive(Debug, Clone)]
enum DocumentEdit {
    SetRef(String, String),
    RemoveRef(String),
    SetRecord(String, CredentialRecord),
    RemoveRecord(String),
}

fn line_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0;
    for (index, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            spans.push((start, index + 1));
            start = index + 1;
        }
    }
    if start < text.len() {
        spans.push((start, text.len()));
    }
    spans
}

fn line_content(text: &str, span: (usize, usize)) -> &str {
    text[span.0..span.1].trim_end_matches(&['\r', '\n'][..])
}

fn comment_or_blank(line: &str) -> bool {
    let trimmed = line.trim_start_matches([' ', '\t']);
    trimmed.is_empty() || trimmed.starts_with('#')
}

/// Remove the blank/comment region owned by an entry before reparsing for the
/// CST removal. The oracle attaches leading blanks before a section's first
/// entry to the section layout, while a later entry owns its whole contiguous
/// preceding blank/comment region.
fn strip_entry_annotation(text: &str, entry_start: usize, first_entry: bool) -> Option<String> {
    let spans = line_spans(text);
    let entry_line = spans
        .iter()
        .position(|(start, end)| entry_start >= *start && entry_start < *end)?;
    let mut region_start = entry_line;
    while region_start > 0 {
        let previous = region_start - 1;
        if !comment_or_blank(line_content(text, spans[previous])) {
            break;
        }
        region_start = previous;
    }
    let remove_start_line = if first_entry {
        // The oracle puts leading blank lines before a section's first entry
        // in the section layout rather than in `commentBefore`; clearing that
        // comment removes every following comment/blank line but leaves the
        // leading blanks in place.
        (region_start..entry_line).find(|line| {
            line_content(text, spans[*line])
                .trim_start_matches([' ', '\t'])
                .starts_with('#')
        })?
    } else {
        // A later pair owns its whole contiguous preceding blank/comment
        // region in the oracle's CST, including blank lines before the first
        // comment. Deleting the pair removes that entire region.
        if region_start == entry_line {
            return None;
        }
        region_start
    };
    let remove_start = spans[remove_start_line].0;
    let remove_end = spans[entry_line].0;
    Some(format!("{}{}", &text[..remove_start], &text[remove_end..]))
}

fn strip_delete_annotation(text: &str, section: &str, key: &str) -> Option<String> {
    let file = YamlFile::from_str(text).ok()?;
    let root = file.document()?.as_mapping()?;
    let section = root.get_mapping(section)?;
    let entry = section.find_entry_by_key(key)?;
    let entry_start: usize = entry.syntax().text_range().start().into();
    let first_entry = section
        .entries()
        .next()
        .is_some_and(|first| first.syntax().text_range() == entry.syntax().text_range());
    strip_entry_annotation(text, entry_start, first_entry)
}

/// Normalize a document that has comments but no YAML content the way the
/// oracle's parser does: leading whitespace-only lines and comment indentation
/// are stream layout rather than content, and the first mapping that a write
/// creates starts one blank line after the final comment.
fn comment_only_layout(text: &str) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    let lines: Vec<&str> = text.lines().collect();
    if !lines.iter().all(|line| comment_or_blank(line)) {
        return None;
    }
    if !lines
        .iter()
        .any(|line| line.trim_start_matches([' ', '\t']).starts_with('#'))
    {
        return Some(String::new());
    }
    let mut normalized = Vec::new();
    for line in lines.iter().skip_while(|line| line.trim().is_empty()) {
        let trimmed = line.trim_start_matches([' ', '\t']);
        if let Some(comment) = trimmed.strip_prefix('#') {
            normalized.push(format!("#{comment}"));
        } else {
            normalized.push(String::new());
        }
    }
    while normalized.last().is_some_and(|line| line.is_empty()) {
        normalized.pop();
    }
    Some(format!("{}\n\n", normalized.join("\n")))
}

fn editable_document(text: &str) -> LocalResult<(YamlFile, yaml_edit::Document)> {
    let file = YamlFile::from_str(text)
        .map_err(|_| error("credentials-local: cannot edit the credentials document losslessly"))?;
    let document = file.ensure_document();
    if !document.set("version", DOCUMENT_VERSION) {
        return Err(error(
            "credentials-local: cannot edit a non-mapping credentials document",
        ));
    }
    Ok((file, document))
}

fn editable_section(root: &Mapping, section: &str) -> LocalResult<Mapping> {
    if let Some(mapping) = root.get_mapping(section) {
        return Ok(mapping);
    }
    root.set(section, Mapping::new_pending_block());
    root.get_mapping(section)
        .ok_or_else(|| error("credentials-local: cannot edit the credentials document losslessly"))
}

/// Whether a block-context plain scalar reads back as exactly this string.
/// Interior indicator characters such as `!` are valid YAML here; the oracle's
/// emitter leaves them plain, so its visible spelling is matched rather than
/// yaml-edit's more conservative quoting heuristic.
fn oracle_plain_safe(value: &str) -> bool {
    if value.is_empty()
        || value != value.trim()
        || value.contains(['\n', '\r'])
        || value.starts_with("---")
        || value.starts_with("...")
    {
        return false;
    }
    if value.chars().any(|ch| {
        !matches!(ch, '\t' | '\x20'..='\x7e' | '\u{a0}'..='\u{fffd}' | '\u{10000}'..)
            || matches!(ch, '\u{2028}' | '\u{2029}' | '\u{feff}')
    }) {
        return false;
    }
    let mut chars = value.chars().peekable();
    let first = chars.next().expect("non-empty");
    if matches!(
        first,
        ',' | '['
            | ']'
            | '{'
            | '}'
            | '#'
            | '&'
            | '*'
            | '!'
            | '|'
            | '>'
            | '\''
            | '"'
            | '%'
            | '@'
            | '`'
    ) || (matches!(first, '-' | '?' | ':') && chars.peek().is_none_or(|ch| ch.is_whitespace()))
    {
        return false;
    }
    let mut previous = first;
    for (index, ch) in value.char_indices().skip(1) {
        if ch == '#' && previous.is_whitespace() {
            return false;
        }
        if ch == ':' {
            let next = value[index + ch.len_utf8()..].chars().next();
            if next.is_none_or(|next| next.is_whitespace()) {
                return false;
            }
        }
        previous = ch;
    }
    if matches!(
        value,
        "null"
            | "Null"
            | "NULL"
            | "~"
            | "true"
            | "True"
            | "TRUE"
            | "false"
            | "False"
            | "FALSE"
            | ".nan"
            | ".NaN"
            | ".NAN"
    ) {
        return false;
    }
    let unsigned = value
        .strip_prefix('+')
        .or_else(|| value.strip_prefix('-'))
        .unwrap_or(value);
    if matches!(unsigned, ".inf" | ".Inf" | ".INF") {
        return false;
    }
    if value.parse::<f64>().is_ok()
        || value.strip_prefix("0x").is_some_and(|digits| {
            !digits.is_empty() && digits.chars().all(|ch| ch.is_ascii_hexdigit())
        })
        || value.strip_prefix("0o").is_some_and(|digits| {
            !digits.is_empty() && digits.chars().all(|ch| matches!(ch, '0'..='7'))
        })
    {
        return false;
    }
    true
}

/// Parse one already-spelled scalar into a node that can be copied into the
/// lossless document tree.
fn scalar_from_rendered_text(scalar_text: &str) -> LocalResult<yaml_edit::Scalar> {
    let rendered = format!("value: {scalar_text}\n");
    let document = yaml_edit::Document::from_str(&rendered)
        .map_err(|_| error("credentials-local: cannot render a credential value"))?;
    document
        .as_mapping()
        .and_then(|mapping| mapping.get("value"))
        .and_then(|node| node.as_scalar().cloned())
        .ok_or_else(|| error("credentials-local: cannot render a credential value"))
}

fn yaml_double_quoted(value: &str) -> String {
    let mut rendered = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\0' => rendered.push_str("\\0"),
            '\u{7}' => rendered.push_str("\\a"),
            '\u{8}' => rendered.push_str("\\b"),
            '\t' => rendered.push_str("\\t"),
            '\n' => rendered.push_str("\\n"),
            '\u{b}' => rendered.push_str("\\v"),
            '\u{c}' => rendered.push_str("\\f"),
            '\r' => rendered.push_str("\\r"),
            '\u{1b}' => rendered.push_str("\\e"),
            '"' => rendered.push_str("\\\""),
            '\\' => rendered.push_str("\\\\"),
            ch if ch < ' ' || ch == '\u{7f}' => {
                rendered.push_str(&format!("\\x{:02X}", ch as u32));
            }
            ch if matches!(
                ch,
                '\u{80}'..='\u{9f}' | '\u{2028}' | '\u{2029}' | '\u{feff}'
            ) =>
            {
                rendered.push_str(&format!("\\u{:04X}", ch as u32));
            }
            ch => rendered.push(ch),
        }
    }
    rendered.push('"');
    rendered
}

/// Render a string the way the oracle's YAML emitter does for the common
/// scalar shapes credential values and payload fields take: plain where it
/// reads back unchanged, a literal block for ordinary multiline text, and a
/// quoted scalar otherwise. `parent_column` is the column of the owning key
/// or dash, which determines the block scalar body's indentation.
fn oracle_string_yaml(value: &str, parent_column: usize) -> String {
    if oracle_plain_safe(value) {
        return value.to_owned();
    }
    if value.contains('\n') && !value.contains('\r') {
        let rendered = ScalarValue::string(value).to_yaml_string_with_indent(parent_column, 2);
        if rendered.starts_with(['|', '>']) {
            return rendered;
        }
    }
    if value.contains('"') && !value.contains('\'') {
        return format!("'{}'", value.replace('\'', "''"));
    }
    yaml_double_quoted(value)
}

fn oracle_key_yaml(key: &str) -> String {
    if oracle_plain_safe(key) && !key.contains(['\n', '\r']) {
        return key.to_owned();
    }
    if key.contains('"') && !key.contains('\'') && !key.contains(['\n', '\r']) {
        return format!("'{}'", key.replace('\'', "''"));
    }
    yaml_double_quoted(key)
}

fn json_scalar_yaml(value: &Value, parent_column: usize) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => oracle_string_yaml(value, parent_column),
        Value::Array(_) | Value::Object(_) => {
            unreachable!("collections are rendered by the caller")
        }
    }
}

fn write_json_object_entries(
    output: &mut String,
    object: &Map<String, Value>,
    key_indent: usize,
    mut first_prefix: Option<&str>,
) {
    for (key, value) in object {
        if let Some(prefix) = first_prefix.take() {
            output.push_str(prefix);
        } else {
            output.push_str(&" ".repeat(key_indent));
        }
        output.push_str(&oracle_key_yaml(key));
        output.push(':');
        write_json_value_after_key(output, value, key_indent);
    }
}

fn write_json_sequence_entries(
    output: &mut String,
    values: &[Value],
    dash_indent: usize,
    mut first_prefix: Option<&str>,
) {
    for value in values {
        if let Some(prefix) = first_prefix.take() {
            output.push_str(prefix);
        } else {
            output.push_str(&" ".repeat(dash_indent));
        }
        output.push('-');
        write_json_value_after_dash(output, value, dash_indent);
    }
}

fn write_json_value_after_key(output: &mut String, value: &Value, key_indent: usize) {
    match value {
        Value::Object(object) if object.is_empty() => output.push_str(" {}\n"),
        Value::Array(values) if values.is_empty() => output.push_str(" []\n"),
        Value::Object(object) => {
            output.push('\n');
            write_json_object_entries(output, object, key_indent + 2, None);
        }
        Value::Array(values) => {
            output.push('\n');
            write_json_sequence_entries(output, values, key_indent + 2, None);
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
            output.push(' ');
            output.push_str(&json_scalar_yaml(value, key_indent));
            output.push('\n');
        }
    }
}

fn write_json_value_after_dash(output: &mut String, value: &Value, dash_indent: usize) {
    match value {
        Value::Object(object) if object.is_empty() => output.push_str(" {}\n"),
        Value::Array(values) if values.is_empty() => output.push_str(" []\n"),
        Value::Object(object) => {
            output.push(' ');
            write_json_object_entries(output, object, dash_indent + 2, Some(""));
        }
        Value::Array(values) => {
            output.push(' ');
            write_json_sequence_entries(output, values, dash_indent + 2, Some(""));
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
            output.push(' ');
            output.push_str(&json_scalar_yaml(value, dash_indent));
            output.push('\n');
        }
    }
}

fn generated_ref_scalar(value: &str) -> LocalResult<yaml_edit::Scalar> {
    let scalar = scalar_from_rendered_text(&oracle_string_yaml(value, 0))?;
    if scalar.as_string() != value {
        return Err(error(
            "credentials-local: cannot render a credential value losslessly",
        ));
    }
    Ok(scalar)
}

fn generated_record_mapping(record: &CredentialRecord) -> LocalResult<Mapping> {
    let mut rendered = String::new();
    rendered.push_str("kind: ");
    rendered.push_str(record.kind());
    rendered.push('\n');
    match record {
        CredentialRecord::ApiKey { key, env } => {
            if let Some(key) = key {
                rendered.push_str("key: ");
                rendered.push_str(&oracle_string_yaml(key, 0));
                rendered.push('\n');
            }
            if let Some(env) = env {
                let object = Value::Object(
                    env.iter()
                        .map(|(name, value)| (name.clone(), Value::String(value.clone())))
                        .collect(),
                );
                rendered.push_str("env:");
                write_json_value_after_key(&mut rendered, &object, 0);
            }
        }
        CredentialRecord::Grant { payload } => {
            rendered.push_str("payload:");
            write_json_value_after_key(&mut rendered, payload, 0);
        }
    }
    let document = yaml_edit::Document::from_str(&rendered)
        .map_err(|_| error("credentials-local: cannot render a credential record"))?;
    document
        .as_mapping()
        .ok_or_else(|| error("credentials-local: cannot render a credential record"))
}

/// Render one write through a lossless YAML tree so comments and the spelling
/// of every untouched node survive byte for byte. Only the credential-owned
/// entry and a missing section/container are rebuilt.
fn render_edit(text: Option<&str>, edit: &DocumentEdit) -> LocalResult<String> {
    let source = text.unwrap_or("");
    let stripped;
    let source = match edit {
        DocumentEdit::RemoveRef(key) => match strip_delete_annotation(source, "refs", key) {
            Some(text) => {
                stripped = text;
                stripped.as_str()
            }
            None => source,
        },
        DocumentEdit::RemoveRecord(key) => match strip_delete_annotation(source, "records", key) {
            Some(text) => {
                stripped = text;
                stripped.as_str()
            }
            None => source,
        },
        DocumentEdit::SetRef(_, _) | DocumentEdit::SetRecord(_, _) => source,
    };
    let comment_only;
    let source = match comment_only_layout(source) {
        Some(layout) => {
            comment_only = layout;
            comment_only.as_str()
        }
        None => source,
    };
    let (file, document) = editable_document(source)?;
    let root = document.as_mapping().ok_or_else(|| {
        error("credentials-local: cannot edit a non-mapping credentials document")
    })?;
    match edit {
        DocumentEdit::SetRef(key, value) => {
            editable_section(&root, "refs")?.set(key.as_str(), generated_ref_scalar(value)?);
        }
        DocumentEdit::RemoveRef(key) => {
            if let Some(refs) = root.get_mapping("refs") {
                refs.remove(key.as_str());
            }
        }
        DocumentEdit::SetRecord(key, record) => {
            editable_section(&root, "records")?
                .set(key.as_str(), generated_record_mapping(record)?);
        }
        DocumentEdit::RemoveRecord(key) => {
            if let Some(records) = root.get_mapping("records") {
                records.remove(key.as_str());
            }
        }
    }
    Ok(file.to_string())
}

async fn assert_owner_only(filename: &Path) -> LocalResult<()> {
    match tokio::fs::metadata(filename).await {
        Ok(metadata) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                let offending = metadata.mode() & GROUP_OTHER_BITS;
                if offending != 0 {
                    return Err(error(format!(
                        "credentials-local: {} is readable beyond its owner (mode {:o}); run \"chmod 600 {}\" before starting again",
                        filename.display(),
                        metadata.mode() & 0o777,
                        filename.display(),
                    )));
                }
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

impl From<std::io::Error> for CredentialsLocalError {
    fn from(value: std::io::Error) -> Self {
        error(value.to_string())
    }
}

/// Cooperative cross-process writer lock. The lock is a sibling sentinel because
/// Rust's standard library exposes no portable whole-file flock API; every
/// writer in this implementation honors it, and integration may replace it with
/// the platform-native atomic-write owner without changing store semantics.
struct FileLock {
    path: PathBuf,
}

/// The oracle's lock path is the filename with `.lock` *appended* —
/// `.credentials.yaml.lock` — never an extension replacement, because the
/// sibling sentinel is part of the cross-process write protocol every
/// implementation of this store honors.
fn lock_path(filename: &Path) -> PathBuf {
    let mut path = filename.as_os_str().to_owned();
    path.push(".lock");
    PathBuf::from(path)
}

/// Retry cadence for a contended lock, mirrored from the oracle's
/// `dsh-atomic-write`: robustness invariants of the write protocol rather
/// than deployment tunables.
const LOCK_RETRY_INITIAL_MS: u64 = 20;
const LOCK_RETRY_MAX_MS: u64 = 200;

/// Whether the process a lock record names has exited. The oracle's terms: a
/// holder under another user still exists, a reused PID keeps its lock, and a
/// record this process cannot parse is not proof of death.
#[cfg(unix)]
fn holder_exited(record: &str) -> bool {
    let Ok(pid) = record.trim().parse::<i32>() else {
        return false;
    };
    if pid == std::process::id() as i32 {
        return false;
    }
    // kill(pid, 0): 0 or EPERM means the holder exists; ESRCH means it exited.
    if unsafe { libc::kill(pid, 0) } == 0 {
        return false;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}

/// Windows has no POSIX signal probe; the oracle's POSIX behavior governs the
/// platforms this store ships on, and a conservative "holder lives" answer
/// here means a stale lock is waited rather than stolen.
#[cfg(not(unix))]
fn holder_exited(_record: &str) -> bool {
    false
}

async fn read_lock_record(path: &Path) -> Option<String> {
    tokio::fs::read_to_string(path).await.ok()
}

/// Remove the lock when its recorded holder exited, under the oracle's claim
/// protocol: contenders that read the same record serialize on a claim file
/// named after it, re-read the lock under the claim, and remove it only when
/// it still holds that record and that PID is still gone.
async fn take_over_exited_lock(path: &Path) -> LocalResult<bool> {
    let Some(record) = read_lock_record(path).await else {
        return Ok(false);
    };
    if !holder_exited(&record) {
        return Ok(false);
    }
    use sha2::Digest;
    let digest = sha2::Sha256::digest(record.as_bytes());
    let claim = format!(
        "{}.takeover-{}",
        path.display(),
        digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()[..16]
            .to_owned()
    );
    let claim = PathBuf::from(claim);
    let claimed = match tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&claim)
        .await
    {
        Ok(file) => {
            drop(file);
            true
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => false,
        Err(error) => return Err(error.into()),
    };
    if !claimed {
        return Ok(false);
    }
    let removed = async {
        if read_lock_record(path).await.as_deref() != Some(record.as_str())
            || !holder_exited(&record)
        {
            return false;
        }
        tokio::fs::remove_file(path).await.is_ok()
    }
    .await;
    // A claim left behind names a record that is no longer the lock, so it
    // blocks no later takeover.
    let _ = tokio::fs::remove_file(&claim).await;
    Ok(removed)
}

impl FileLock {
    async fn acquire(filename: &Path) -> LocalResult<Self> {
        let path = lock_path(filename);
        let start = Instant::now();
        let mut delay = LOCK_RETRY_INITIAL_MS;
        loop {
            match tokio::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .await
            {
                Ok(mut file) => {
                    // The record lets a contender take the lock over when this
                    // process dies holding it; a partial write is no worse
                    // than the oracle's, which faces the same atomicity terms.
                    use tokio::io::AsyncWriteExt;
                    let _ = file
                        .write_all(format!("{}\n", std::process::id()).as_bytes())
                        .await;
                    drop(file);
                    return Ok(Self { path });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    if take_over_exited_lock(&path).await? {
                        continue;
                    }
                    if start.elapsed() >= Duration::from_millis(DOCUMENT_LOCK_WAIT_MS) {
                        return Err(CredentialsLocalError(format!(
                            "credentials-local: timed out waiting for the credentials document lock at {}",
                            path.display()
                        )));
                    }
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                    delay = (delay * 2).min(LOCK_RETRY_MAX_MS);
                }
                Err(error) => return Err(error.into()),
            }
        }
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

async fn write_file_atomic(filename: &Path, text: &str) -> LocalResult<()> {
    if let Some(parent) = filename.parent() {
        tokio::fs::create_dir_all(parent).await?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ =
                tokio::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700)).await;
        }
    }
    let temp = filename.with_extension(format!("tmp-{}", std::process::id()));
    #[cfg(windows)]
    let protected;
    #[cfg(windows)]
    let bytes = if dpapi::protected_path(filename) {
        protected = dpapi::protect(text.as_bytes())?;
        protected.as_slice()
    } else {
        text.as_bytes()
    };
    #[cfg(not(windows))]
    let bytes = text.as_bytes();
    tokio::fs::write(&temp, bytes).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600)).await?;
    }
    if let Err(error) = tokio::fs::rename(&temp, filename).await {
        let _ = tokio::fs::remove_file(&temp).await;
        return Err(error.into());
    }
    Ok(())
}

async fn read_document(filename: &Path) -> LocalResult<Option<String>> {
    #[cfg(windows)]
    if dpapi::protected_path(filename) {
        return match tokio::fs::read(filename).await {
            Ok(bytes) => dpapi::unprotect(&bytes).map(Some).map_err(Into::into),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        };
    }
    match tokio::fs::read_to_string(filename).await {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn parse_dotenv(text: &str) -> HashMap<String, String> {
    let mut values = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim();
        if !is_credential_ref_name(name) {
            continue;
        }
        let value = value.trim();
        let value = if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
            value[1..value.len() - 1]
                .replace("\\n", "\n")
                .replace("\\\"", "\"")
        } else if value.len() >= 2 && value.starts_with('\'') && value.ends_with('\'') {
            value[1..value.len() - 1].to_owned()
        } else {
            value.split_whitespace().next().unwrap_or("").to_owned()
        };
        if !value.is_empty() {
            values.insert(name.to_owned(), value);
        }
    }
    values
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialStoreEvent {
    ReferenceUpdated(CredentialRef),
    RecordUpdated(CredentialKey),
}

#[derive(Default)]
struct Snapshot {
    text: Option<String>,
    document: CredentialsDocument,
    closed: bool,
}

/// File-backed credentials provider with managed-store > process-env >
/// project-.env > user-.env precedence.
pub struct LocalCredentialProvider {
    spec: ResolvedSpec,
    state: Arc<Mutex<Snapshot>>,
    events: broadcast::Sender<CredentialStoreEvent>,
    project_env_path: PathBuf,
    user_env_path: PathBuf,
}

impl LocalCredentialProvider {
    /// Load the initial document. An existing invalid document fails loud;
    /// absence means an empty store.
    pub async fn open(config: Config) -> LocalResult<Self> {
        let spec = resolve_spec(&config);
        assert_owner_only(&spec.filename).await?;
        let text = read_document(&spec.filename).await?;
        let text = match text.as_deref().and_then(render_flat_layout_migration) {
            Some(migrated) => {
                write_file_atomic(&spec.filename, &migrated).await?;
                Some(migrated)
            }
            None => text,
        };
        let document = match &text {
            None => CredentialsDocument::default(),
            Some(text) => parse_credentials_document(text, &spec.filename.display().to_string())?,
        };
        let home = resolve_dsh_home(config.dsh_home.as_deref());
        let (events, _) = broadcast::channel(64);
        Ok(Self {
            spec,
            state: Arc::new(Mutex::new(Snapshot {
                text,
                document,
                closed: false,
            })),
            events,
            project_env_path: std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(".env"),
            user_env_path: home.join(".env"),
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CredentialStoreEvent> {
        self.events.subscribe()
    }

    pub fn filename(&self) -> &Path {
        &self.spec.filename
    }

    pub async fn close(&self) {
        self.state.lock().await.closed = true;
    }

    /// Reload external edits wholesale. Invalid text fails loud to callers;
    /// integration watchers should retain the last good snapshot and warn.
    pub async fn reload(&self) -> LocalResult<Vec<CredentialStoreEvent>> {
        assert_owner_only(&self.spec.filename).await?;
        let text = read_document(&self.spec.filename).await?;
        let document = match &text {
            None => CredentialsDocument::default(),
            Some(text) => {
                parse_credentials_document(text, &self.spec.filename.display().to_string())?
            }
        };
        let mut state = self.state.lock().await;
        if state.closed || state.text == text {
            return Ok(Vec::new());
        }
        let events = changed_events(&state.document, &document);
        state.text = text;
        state.document = document;
        drop(state);
        for event in &events {
            let _ = self.events.send(event.clone());
        }
        Ok(events)
    }

    fn inherited(reference: &CredentialRef) -> Option<String> {
        std::env::var(reference.as_str())
            .ok()
            .filter(|value| !value.is_empty())
    }

    async fn dotenv_fallback(&self, reference: &CredentialRef) -> Option<(String, &'static str)> {
        for (path, source) in [
            (&self.project_env_path, "project-env"),
            (&self.user_env_path, "user-env"),
        ] {
            if let Ok(text) = tokio::fs::read_to_string(path).await
                && let Some(value) = parse_dotenv(&text)
                    .get(reference.as_str())
                    .filter(|value| !value.is_empty())
            {
                return Some((value.clone(), source));
            }
        }
        None
    }

    async fn mutate_document<T>(
        &self,
        closed_verb: &str,
        mutate: impl FnOnce(
            &mut CredentialsDocument,
        )
            -> LocalResult<(T, Option<CredentialStoreEvent>, Option<DocumentEdit>)>,
    ) -> LocalResult<T> {
        let state = self.state.lock().await;
        if state.closed {
            return Err(error(format!(
                "credentials-local is disposed: cannot {closed_verb}"
            )));
        }
        drop(state);
        if let Some(parent) = self.spec.filename.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let _lock = FileLock::acquire(&self.spec.filename).await?;
        // Fold in any external state not yet observed before deciding/writing.
        self.reload().await?;
        let mut state = self.state.lock().await;
        if state.closed {
            return Err(error(format!(
                "credentials-local was disposed before the queued {closed_verb} ran"
            )));
        }
        let mut document = state.document.clone();
        let (result, event, edit) = mutate(&mut document)?;
        let Some(edit) = edit else {
            return Ok(result);
        };
        let next_text = render_edit(state.text.as_deref(), &edit)?;
        write_file_atomic(&self.spec.filename, &next_text).await?;
        state.text = Some(next_text);
        state.document = document;
        drop(state);
        if let Some(event) = event {
            let _ = self.events.send(event);
        }
        Ok(result)
    }
}

fn changed_events(
    previous: &CredentialsDocument,
    next: &CredentialsDocument,
) -> Vec<CredentialStoreEvent> {
    let mut events = Vec::new();
    for key in previous
        .refs
        .keys()
        .chain(next.refs.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        if previous.refs.get(key) != next.refs.get(key)
            && let Ok(reference) = credential_ref(key)
        {
            events.push(CredentialStoreEvent::ReferenceUpdated(reference));
        }
    }
    for key in previous
        .records
        .keys()
        .chain(next.records.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        if previous.records.get(key) != next.records.get(key)
            && let Ok(key) = parse_credential_key(key)
        {
            events.push(CredentialStoreEvent::RecordUpdated(key));
        }
    }
    events
}

fn store_error(
    error: CredentialsLocalError,
) -> dsh_credentials_credentials::units::u007a::CredentialStoreError {
    dsh_credentials_credentials::units::u007a::CredentialStoreError::new(
        error.0,
        "CREDENTIALS_LOCAL",
    )
}

#[async_trait]
impl CredentialProvider for LocalCredentialProvider {
    async fn resolve(
        &self,
        reference: &CredentialRef,
    ) -> Result<
        Option<ResolvedCredential>,
        dsh_credentials_credentials::units::u007a::CredentialStoreError,
    > {
        let state = self.state.lock().await;
        if let Some(value) = state.document.refs.get(reference.as_str()) {
            return Ok(Some(ResolvedCredential {
                value: value.clone(),
                source: "file".into(),
            }));
        }
        drop(state);
        if let Some(value) = Self::inherited(reference) {
            return Ok(Some(ResolvedCredential {
                value,
                source: "env".into(),
            }));
        }
        if let Some((value, source)) = self.dotenv_fallback(reference).await {
            return Ok(Some(ResolvedCredential {
                value,
                source: source.into(),
            }));
        }
        Ok(None)
    }

    async fn describe(
        &self,
        reference: &CredentialRef,
    ) -> Result<CredentialInfo, dsh_credentials_credentials::units::u007a::CredentialStoreError>
    {
        let state = self.state.lock().await;
        if let Some(value) = state.document.refs.get(reference.as_str()) {
            return Ok(CredentialInfo {
                configured: true,
                source: Some("file".into()),
                writable: true,
                masked: Some(mask_credential(value)),
            });
        }
        drop(state);
        if Self::inherited(reference).is_some() {
            return Ok(CredentialInfo {
                configured: true,
                source: Some("env".into()),
                writable: true,
                masked: None,
            });
        }
        if self.dotenv_fallback(reference).await.is_some() {
            // Exact source is re-resolved rather than exposed by the boolean check.
            let source = self
                .dotenv_fallback(reference)
                .await
                .map(|(_, source)| source.to_owned());
            return Ok(CredentialInfo {
                configured: true,
                source,
                writable: true,
                masked: None,
            });
        }
        Ok(CredentialInfo {
            configured: false,
            source: None,
            writable: true,
            masked: None,
        })
    }

    async fn set(
        &self,
        reference: &CredentialRef,
        value: &str,
    ) -> Result<(), dsh_credentials_credentials::units::u007a::CredentialStoreError> {
        if value.is_empty() {
            return Err(
                dsh_credentials_credentials::units::u007a::CredentialStoreError::new(
                    format!(
                        "credentials-local: an empty value cannot be stored for \"{reference}\"; use unset"
                    ),
                    "INVALID_CREDENTIAL",
                ),
            );
        }
        let reference = reference.clone();
        let value = value.to_owned();
        self.mutate_document("set", move |document| {
            let key = reference.to_string();
            document.refs.insert(key.clone(), value.clone());
            Ok((
                (),
                Some(CredentialStoreEvent::ReferenceUpdated(reference)),
                Some(DocumentEdit::SetRef(key, value)),
            ))
        })
        .await
        .map_err(store_error)
    }

    async fn unset(
        &self,
        reference: &CredentialRef,
    ) -> Result<(), dsh_credentials_credentials::units::u007a::CredentialStoreError> {
        let reference = reference.clone();
        self.mutate_document("unset", move |document| {
            let key = reference.to_string();
            if document.refs.remove(&key).is_none() {
                return Ok(((), None, None));
            }
            Ok((
                (),
                Some(CredentialStoreEvent::ReferenceUpdated(reference)),
                Some(DocumentEdit::RemoveRef(key)),
            ))
        })
        .await
        .map_err(store_error)
    }

    async fn read_record(
        &self,
        key: &CredentialKey,
    ) -> Result<
        Option<CredentialRecord>,
        dsh_credentials_credentials::units::u007a::CredentialStoreError,
    > {
        Ok(self
            .state
            .lock()
            .await
            .document
            .records
            .get(key.as_str())
            .cloned())
    }

    async fn describe_record(
        &self,
        key: &CredentialKey,
    ) -> Result<CredentialRecordInfo, dsh_credentials_credentials::units::u007a::CredentialStoreError>
    {
        let stored = self
            .state
            .lock()
            .await
            .document
            .records
            .get(key.as_str())
            .cloned();
        Ok(match stored {
            None => CredentialRecordInfo {
                configured: false,
                kind: None,
                writable: true,
            },
            Some(record) => CredentialRecordInfo {
                configured: true,
                kind: Some(record.kind().to_owned()),
                writable: true,
            },
        })
    }

    async fn list_records(
        &self,
    ) -> Result<
        Vec<CredentialRecordEntry>,
        dsh_credentials_credentials::units::u007a::CredentialStoreError,
    > {
        Ok(self
            .state
            .lock()
            .await
            .document
            .records
            .iter()
            .filter_map(|(key, record)| {
                parse_credential_key(key)
                    .ok()
                    .map(|key| CredentialRecordEntry {
                        key,
                        kind: record.kind().to_owned(),
                    })
            })
            .collect())
    }

    async fn modify_record<'a>(
        &'a self,
        key: &'a CredentialKey,
        mutate: CredentialMutation<'a>,
    ) -> Result<
        Option<CredentialRecord>,
        dsh_credentials_credentials::units::u007a::CredentialStoreError,
    > {
        let key = key.clone();
        self.modify_record_exclusive(&key, mutate).await
    }

    async fn delete_record(
        &self,
        key: &CredentialKey,
    ) -> Result<(), dsh_credentials_credentials::units::u007a::CredentialStoreError> {
        let key = key.clone();
        self.mutate_document("delete", move |document| {
            let record_key = key.as_str().to_owned();
            if document.records.remove(&record_key).is_none() {
                return Ok(((), None, None));
            }
            Ok((
                (),
                Some(CredentialStoreEvent::RecordUpdated(key)),
                Some(DocumentEdit::RemoveRecord(record_key)),
            ))
        })
        .await
        .map_err(store_error)
    }
}

impl LocalCredentialProvider {
    /// Native async read-modify-write path. This is the operation the trait
    /// exposes across the TypeScript seam; it is separate only because Rust's
    /// object-safe trait cannot pass a lifetime-bound async closure cleanly.
    pub async fn modify_record_async(
        &self,
        key: &CredentialKey,
        mutate: impl FnOnce(
            Option<CredentialRecord>,
        ) -> dsh_prelude::futures::future::BoxFuture<
            'static,
            Option<CredentialRecord>,
        >,
    ) -> Result<
        Option<CredentialRecord>,
        dsh_credentials_credentials::units::u007a::CredentialStoreError,
    > {
        self.modify_record_exclusive(key, mutate).await
    }

    /// Serialized read-decide-replace under the document's writer lock,
    /// faithful to the oracle's `modifyRecord`: the file lock is acquired
    /// first, the document is reconciled from disk, and only then does the
    /// caller's decision run — while the lock is still held, because the
    /// decision this half exists to serve (an owner refreshing an expired
    /// token) includes a network round trip, and [`DOCUMENT_LOCK_WAIT_MS`] is
    /// sized for exactly that holder. Deciding against the record as this
    /// process last saw it would lose whichever of two concurrent rotations
    /// wrote first.
    async fn modify_record_exclusive<F, Fut>(
        &self,
        key: &CredentialKey,
        mutate: F,
    ) -> Result<
        Option<CredentialRecord>,
        dsh_credentials_credentials::units::u007a::CredentialStoreError,
    >
    where
        F: FnOnce(Option<CredentialRecord>) -> Fut,
        Fut: std::future::Future<Output = Option<CredentialRecord>>,
    {
        {
            let state = self.state.lock().await;
            if state.closed {
                return Err(store_error(error(format!(
                    "credentials-local is disposed: cannot modify \"{key}\""
                ))));
            }
        }
        if let Some(parent) = self.spec.filename.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| store_error(e.into()))?;
        }
        let _lock = FileLock::acquire(&self.spec.filename)
            .await
            .map_err(store_error)?;
        // Read-modify-write: `mutate` must decide against the record as it
        // stands now, not as this process last saw it — another process may
        // have rotated it since.
        self.reload().await.map_err(store_error)?;
        let current = {
            let state = self.state.lock().await;
            if state.closed {
                return Err(store_error(error(format!(
                    "credentials-local was disposed before the queued \"{key}\" modify ran"
                ))));
            }
            state.document.records.get(key.as_str()).cloned()
        };
        let next = mutate(current.clone()).await;
        let Some(next) = next else { return Ok(current) };
        // Admitted before it is rendered: what the read path would refuse is
        // refused here first, so a caller can never persist a document the
        // next boot rejects, and a value refused here has not been stored.
        if let CredentialRecord::ApiKey { key: api_key, env } = &next {
            if api_key.as_deref() == Some("") {
                return Err(
                    dsh_credentials_credentials::units::u007a::CredentialStoreError::new(
                        format!(
                            "credentials-local: record \"{key}\" has an empty key; omit the field instead"
                        ),
                        "INVALID_CREDENTIAL",
                    ),
                );
            }
            if let Some(env) = env {
                for (name, value) in env {
                    if credential_ref(name).is_err() || value.is_empty() {
                        return Err(
                            dsh_credentials_credentials::units::u007a::CredentialStoreError::new(
                                format!(
                                    "credentials-local: record \"{key}\" env \"{name}\" must be a non-empty string"
                                ),
                                "INVALID_CREDENTIAL",
                            ),
                        );
                    }
                }
            }
        }
        let mut state = self.state.lock().await;
        if state.closed {
            return Err(store_error(error(format!(
                "credentials-local was disposed before the queued \"{key}\" modify ran"
            ))));
        }
        let mut document = state.document.clone();
        document
            .records
            .insert(key.as_str().to_owned(), next.clone());
        let next_text = render_edit(
            state.text.as_deref(),
            &DocumentEdit::SetRecord(key.as_str().to_owned(), next.clone()),
        )
        .map_err(store_error)?;
        write_file_atomic(&self.spec.filename, &next_text)
            .await
            .map_err(store_error)?;
        state.text = Some(next_text);
        state.document = document;
        drop(state);
        // After the commit, on the same terms as a reference write: a broken
        // observer must never make the durable write look failed.
        let _ = self
            .events
            .send(CredentialStoreEvent::RecordUpdated(key.clone()));
        Ok(Some(next))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_strict_document() {
        let document = parse_credentials_document(
            "version: 1\nrefs:\n  DEEPSEEK_API_KEY: sk-test\nrecords:\n  llm-x/model:\n    kind: grant\n    payload:\n      token: abc\nforeign: keep\n",
            "test",
        ).unwrap();
        assert_eq!(document.refs["DEEPSEEK_API_KEY"], "sk-test");
        assert_eq!(document.ignored_keys, vec!["foreign"]);
    }

    #[test]
    fn rejects_unversioned_document() {
        assert!(parse_credentials_document("A: b\n", "test").is_err());
    }

    #[test]
    fn recognizes_flat_migration() {
        let migrated = render_flat_layout_migration("A: b\n").unwrap();
        assert_eq!(migrated, "version: 1\nrefs:\n  A: b\n");
    }

    #[test]
    fn renders_oracles_new_document_and_empty_refs_shape() {
        let written = render_edit(
            None,
            &DocumentEdit::SetRef("DSH_CRED_TEST".into(), "sk-fresh".into()),
        )
        .unwrap();
        assert_eq!(written, "version: 1\nrefs:\n  DSH_CRED_TEST: sk-fresh\n");

        let removed = render_edit(
            Some("version: 1\nrefs:\n  DSH_CRED_TEST: only\n"),
            &DocumentEdit::RemoveRef("DSH_CRED_TEST".into()),
        )
        .unwrap();
        assert_eq!(removed, "version: 1\nrefs: {}\n");
    }

    #[test]
    fn reference_values_round_trip_through_generated_yaml() {
        for value in [
            "line one\nline two",
            "both ' and \"",
            "12345",
            "new value!",
            "contains: colon",
            "contains # hash",
        ] {
            let written = render_edit(
                None,
                &DocumentEdit::SetRef("DSH_CRED_TEST".into(), value.into()),
            )
            .unwrap();
            let parsed = parse_credentials_document(&written, "test").unwrap();
            assert_eq!(parsed.refs["DSH_CRED_TEST"], value);
        }
        let plain = render_edit(
            None,
            &DocumentEdit::SetRef("DSH_CRED_TEST".into(), "new value!".into()),
        )
        .unwrap();
        assert!(plain.contains("DSH_CRED_TEST: new value!\n"));

        let multiline = render_edit(
            None,
            &DocumentEdit::SetRef("DSH_CRED_TEST".into(), "line one\nline two".into()),
        )
        .unwrap();
        assert_eq!(
            multiline,
            "version: 1\nrefs:\n  DSH_CRED_TEST: |-\n    line one\n    line two\n"
        );
        let typed = render_edit(
            None,
            &DocumentEdit::SetRef("DSH_CRED_TEST".into(), "12345".into()),
        )
        .unwrap();
        assert_eq!(typed, "version: 1\nrefs:\n  DSH_CRED_TEST: \"12345\"\n");
    }

    #[test]
    fn generated_records_use_the_oracles_field_order() {
        let api_key = render_edit(
            None,
            &DocumentEdit::SetRecord(
                "llm-pi-ai/testbed".into(),
                CredentialRecord::ApiKey {
                    key: Some("sk-test".into()),
                    env: Some(BTreeMap::from([("DSH_CRED_TEST".into(), "env".into())])),
                },
            ),
        )
        .unwrap();
        assert_eq!(
            api_key,
            "version: 1\nrecords:\n  llm-pi-ai/testbed:\n    kind: api-key\n    key: sk-test\n    env:\n      DSH_CRED_TEST: env\n"
        );

        let grant = render_edit(
            None,
            &DocumentEdit::SetRecord(
                "llm-pi-ai/testbed".into(),
                CredentialRecord::Grant {
                    payload: Value::Object(Map::from_iter([(
                        "refresh".into(),
                        Value::String("rt".into()),
                    )])),
                },
            ),
        )
        .unwrap();
        assert_eq!(
            grant,
            "version: 1\nrecords:\n  llm-pi-ai/testbed:\n    kind: grant\n    payload:\n      refresh: rt\n"
        );
    }

    #[test]
    fn generated_nested_payloads_match_the_oracles_block_layout() {
        let payload = serde_json::json!({
            "scopes": ["a", "b"],
            "items": [{"a": 1, "b": 2}, {"c": []}],
            "empty": {},
        });
        let written = render_edit(
            None,
            &DocumentEdit::SetRecord(
                "llm-pi-ai/testbed".into(),
                CredentialRecord::Grant { payload },
            ),
        )
        .unwrap();
        assert_eq!(
            written,
            concat!(
                "version: 1\nrecords:\n  llm-pi-ai/testbed:\n",
                "    kind: grant\n    payload:\n",
                "      scopes:\n        - a\n        - b\n",
                "      items:\n        - a: 1\n          b: 2\n        - c: []\n",
                "      empty: {}\n",
            )
        );
    }

    #[test]
    fn reference_then_record_write_matches_the_oracles_document_layout() {
        let refs_first = render_edit(
            None,
            &DocumentEdit::SetRef("DSH_CRED_TEST".into(), "sk-live".into()),
        )
        .unwrap();
        let written = render_edit(
            Some(&refs_first),
            &DocumentEdit::SetRecord(
                "llm-pi-ai/testbed".into(),
                CredentialRecord::Grant {
                    payload: Value::Object(Map::from_iter([(
                        "token".into(),
                        Value::String("t".into()),
                    )])),
                },
            ),
        )
        .unwrap();
        assert_eq!(
            written,
            "version: 1\nrefs:\n  DSH_CRED_TEST: sk-live\nrecords:\n  llm-pi-ai/testbed:\n    kind: grant\n    payload:\n      token: t\n"
        );
    }

    #[test]
    fn entry_delete_annotation_ownership_matches_the_oracle() {
        for (source, expected) in [
            (
                "version: 1\nrefs:\n  B: y\n\n  # doomed\n  DSH_CRED_TEST: x\n  C: z\n",
                "version: 1\nrefs:\n  B: y\n  C: z\n",
            ),
            (
                "version: 1\nrefs:\n  B: y\n\n  DSH_CRED_TEST: x\n  C: z\n",
                "version: 1\nrefs:\n  B: y\n  C: z\n",
            ),
            (
                "version: 1\nrefs:\n  # one\n\n  # two\n  DSH_CRED_TEST: x\n",
                "version: 1\nrefs: {}\n",
            ),
            (
                "version: 1\nrefs:\n  B: y\n  # doomed\n  DSH_CRED_TEST: x\n",
                "version: 1\nrefs:\n  B: y\n",
            ),
        ] {
            let written = render_edit(
                Some(source),
                &DocumentEdit::RemoveRef("DSH_CRED_TEST".into()),
            )
            .unwrap();
            assert_eq!(written, expected);
        }

        let source = "version: 1\nrecords:\n  # the one to keep\n  llm-pi-ai/first:\n    kind: grant\n    payload: 1\n  llm-pi-ai/doomed:\n    kind: api-key\n";
        let written = render_edit(
            Some(source),
            &DocumentEdit::RemoveRecord("llm-pi-ai/doomed".into()),
        )
        .unwrap();
        assert_eq!(
            written,
            "version: 1\nrecords:\n  # the one to keep\n  llm-pi-ai/first:\n    kind: grant\n    payload: 1\n"
        );
    }

    #[test]
    fn store_in_comment_only_document_keeps_the_comment() {
        let written = render_edit(
            Some("# deployment note\n"),
            &DocumentEdit::SetRef("DSH_CRED_TEST".into(), "sk-fresh".into()),
        )
        .unwrap();
        assert_eq!(
            written,
            "# deployment note\n\nversion: 1\nrefs:\n  DSH_CRED_TEST: sk-fresh\n"
        );
        let parsed = parse_credentials_document(&written, "test").unwrap();
        assert_eq!(parsed.refs["DSH_CRED_TEST"], "sk-fresh");
    }

    #[test]
    fn masks_long_keys() {
        assert_eq!(mask_credential("abc"), "•••");
        assert_eq!(
            mask_credential("sk-abcdefghijklmnopqrstuvwxyz"),
            "sk-abcde•••••••••••••••••wxyz"
        );
        // Oracle cases from credentials-local/tests/local.spec.ts.
        assert_eq!(mask_credential("plain"), "•••••");
        assert_eq!(mask_credential("abcdefghijklmnop"), "•".repeat(16));
        assert_eq!(
            mask_credential("abcdefghijklmnopq"),
            format!("abcde{}nopq", "•".repeat(8))
        );
        assert_eq!(mask_credential("sk-abcdefghijklmnop"), "•".repeat(19));
        assert_eq!(
            mask_credential("sk-abcdefghijklmnopq"),
            format!("sk-abcde{}nopq", "•".repeat(8))
        );
        assert_eq!(
            mask_credential("sk-proj-abcdefghijklmnopq"),
            format!("sk-proj-{}nopq", "•".repeat(13))
        );
        assert_eq!(mask_credential("abcdefghijklmnop-"), "•".repeat(17));
    }
}
