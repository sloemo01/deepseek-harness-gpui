//! Client half of the custom-connector form. The host owns conversion to a
//! stored entry. Validation only needs the presence of a secret, never its text.

use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;

// No Debug on either wire type: even ordinary-looking fields may be private.
#[derive(Clone, Default, PartialEq, Serialize)]
pub(super) struct DraftRow {
    pub(super) key: String,
    pub(super) value: String,
    pub(super) secret: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) r#ref: Option<String>,
}

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Draft {
    pub(super) name: String,
    pub(super) transport: String,
    pub(super) url: String,
    pub(super) headers: Vec<DraftRow>,
    pub(super) command: String,
    pub(super) args: Vec<String>,
    pub(super) env: Vec<DraftRow>,
    pub(super) cwd: String,
    pub(super) auth: String,
    pub(super) token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) token_ref: Option<String>,
    pub(super) client_id: String,
    pub(super) scope: String,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            name: String::new(),
            transport: "streamable-http".into(),
            url: String::new(),
            headers: vec![],
            command: String::new(),
            args: vec![],
            env: vec![],
            cwd: String::new(),
            auth: "none".into(),
            token: String::new(),
            token_ref: None,
            client_id: String::new(),
            scope: String::new(),
        }
    }
}

const EXPRESSION: &str = "__jsExpr";

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// Recognize only a whole, named reference. Never dereference it.
fn reference(value: &str) -> Option<&str> {
    let name = value.strip_prefix("${credential:")?.strip_suffix('}')?;
    let first = name.as_bytes().first()?;
    ((*first == b'_' || first.is_ascii_alphabetic())
        && name.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric()))
    .then_some(name)
}

fn rows(map: &Value, omit: Option<&str>) -> Vec<DraftRow> {
    map.as_object()
        .into_iter()
        .flatten()
        .filter(|(key, _)| Some(key.as_str()) != omit)
        .map(|(key, value)| {
            let retained = value.as_str().and_then(reference);
            DraftRow {
                key: key.clone(),
                // A credential reference is never shown; its value stays stored.
                value: if retained.is_some() {
                    String::new()
                } else {
                    text(value)
                },
                secret: retained.is_some(),
                r#ref: retained.map(str::to_owned),
            }
        })
        .collect()
}

pub(super) fn from_entry(name: &str, raw: &Value) -> Draft {
    let headers = &raw["headers"];
    let bearer = headers
        .as_object()
        .into_iter()
        .flatten()
        .find(|(key, _)| key.eq_ignore_ascii_case("authorization"))
        .and_then(|(key, value)| {
            Some((
                key.as_str(),
                reference(value.as_str()?.strip_prefix("Bearer ")?)?,
            ))
        });
    Draft {
        name: name.into(),
        transport: if raw["transport"] == "stdio" {
            "stdio"
        } else {
            "streamable-http"
        }
        .into(),
        url: text(&raw["url"]),
        headers: rows(headers, bearer.map(|(key, _)| key)),
        command: text(&raw["command"]),
        args: raw["args"]
            .as_array()
            .into_iter()
            .flatten()
            .map(text)
            .collect(),
        env: rows(&raw["env"], None),
        cwd: text(&raw["cwd"]),
        auth: if bearer.is_some() {
            "token"
        } else if raw.get("oauth").is_some() {
            "oauth"
        } else {
            "none"
        }
        .into(),
        token: String::new(),
        token_ref: bearer.map(|(_, name)| name.to_owned()),
        client_id: text(&raw["oauth"]["clientId"]),
        scope: text(&raw["oauth"]["scope"]),
    }
}

fn normalized(server: &str, field: &str) -> String {
    format!("MCP_{server}_{field}")
        .to_uppercase()
        .encode_utf16()
        .map(|unit| {
            char::from_u32(u32::from(unit))
                .filter(char::is_ascii_alphanumeric)
                .unwrap_or('_')
        })
        .collect()
}

// ECMAScript trim includes BOM but not the NEL control character.
fn trim(text: &str) -> &str {
    text.trim_matches(|c: char| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}'))
}

/// Return the rc.4 problem suffixes in display order. `taken` excludes the
/// open row. Only fields of the active transport participate in validation.
pub(super) fn validate(draft: &Draft, taken: &[String], raw: Option<&Value>) -> Vec<String> {
    let mut problems = vec![];
    let name = &draft.name;
    let valid_name = (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'));
    if !valid_name {
        problems.push("name-invalid".into());
    } else if taken
        .iter()
        .any(|other| normalized(other, "") == normalized(name, ""))
    {
        problems.push("name-taken".into());
    }
    let local = draft.transport == "stdio";
    let (rows, prefix) = if local {
        (&draft.env, "ENV")
    } else {
        (&draft.headers, "HEADER")
    };
    if rows.iter().any(|row| trim(&row.key).is_empty()) {
        problems.push("row-key-missing".into());
    }
    if rows.iter().any(|row| trim(&row.key) == EXPRESSION) {
        problems.push("row-key-reserved".into());
    }
    // A renamed row keeps its reference, which can collide even when its
    // current field name is distinct from every other one.
    let mut fields = HashSet::new();
    let mut refs = HashSet::new();
    if !local && draft.auth == "token" {
        refs.insert(
            draft
                .token_ref
                .clone()
                .unwrap_or_else(|| normalized(name, "TOKEN")),
        );
    }
    if rows.iter().any(|row| {
        let key = trim(&row.key);
        !fields.insert(normalized("", key))
            || (row.secret
                && !refs.insert(
                    row.r#ref
                        .clone()
                        .unwrap_or_else(|| normalized(name, &format!("{prefix}_{key}"))),
                ))
    }) {
        problems.push("row-key-duplicate".into());
    }
    if rows
        .iter()
        .any(|row| row.secret && row.value.is_empty() && row.r#ref.is_none())
    {
        problems.push("row-secret-missing".into());
    }
    if local {
        if trim(&draft.command).is_empty() {
            problems.push("command-missing".into());
        }
        return problems;
    }
    if !url::Url::parse(&draft.url).is_ok_and(|url| matches!(url.scheme(), "http" | "https")) {
        problems.push("url-invalid".into());
    }
    if draft.auth == "token" && draft.token.is_empty() && draft.token_ref.is_none() {
        problems.push("token-missing".into());
    }
    let needs_grant_name =
        draft.auth == "oauth" && raw.and_then(|v| v["oauth"].get("credentialKey")).is_none();
    if needs_grant_name
        && valid_name
        && (!name.as_bytes()[0].is_ascii_lowercase()
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
    {
        problems.push("name-oauth".into());
    }
    if draft.auth != "none"
        && rows
            .iter()
            .any(|row| trim(&row.key).eq_ignore_ascii_case("authorization"))
    {
        problems.push("authorization-header".into());
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(name: &str) -> DraftRow {
        DraftRow {
            key: name.into(),
            ..Default::default()
        }
    }

    fn remote() -> Draft {
        Draft {
            name: "example-one".into(),
            url: "https://example.invalid/mcp".into(),
            ..Default::default()
        }
    }

    #[test]
    fn new_form_uses_remote_defaults_and_omits_absent_references() {
        let mut draft = Draft::default();
        assert_eq!(validate(&draft, &[], None), ["name-invalid", "url-invalid"]);
        draft.headers.push(row("Example"));
        let wire = serde_json::to_value(&draft).unwrap();
        assert!(wire["transport"] == "streamable-http" && wire["auth"] == "none");
        assert!(wire.get("clientId").is_some() && wire.get("tokenRef").is_none());
        assert!(wire["headers"][0].get("ref").is_none());
    }

    #[test]
    fn plain_header_and_environment_values_show_in_the_form() {
        let raw = json!({
            "headers": {"X-Example":"synthetic"},
            "env": {"Example_Name":"", "COUNT":3},
        });
        let draft = from_entry("example", &raw);
        let plain = |key: &str, value: &str| DraftRow {
            value: value.into(),
            ..row(key)
        };
        assert!(draft.headers == [plain("X-Example", "synthetic")]);
        assert!(draft.env.contains(&plain("Example_Name", "")));
        assert!(draft.env.contains(&plain("COUNT", "")));
    }

    #[test]
    fn exact_reference_placeholders_are_preserved_without_replacement_text() {
        let raw = json!({"headers": {
            "AUTHORIZATION": "Bearer ${credential:EXAMPLE_A}",
            "X-Example":"${credential:_EXAMPLE_B}"
        }, "oauth":{"scope":"read"}, "url":"http://example.invalid/"});
        let draft = from_entry("example", &raw);
        assert!(draft.auth == "token" && draft.token.is_empty() && draft.token_ref.is_some());
        assert!(
            draft.headers.len() == 1
                && draft.headers[0].secret
                && draft.headers[0].value.is_empty()
        );
        assert!(validate(&draft, &[], Some(&raw)).is_empty());
        let wire = serde_json::to_value(&draft).unwrap();
        assert!(wire["tokenRef"] == "EXAMPLE_A" && wire["headers"][0]["ref"] == "_EXAMPLE_B");
        assert!(reference("${credential:1}").is_none());
        assert!(reference("prefix ${credential:EXAMPLE}").is_none());
    }

    #[test]
    fn local_checks_ignore_remote_fields_and_report_each_problem_once_in_order() {
        let mut draft = Draft {
            name: "demo-one".into(),
            transport: "stdio".into(),
            command: " \u{feff}".into(),
            env: vec![row(" "), row(" __jsExpr "), row("x-y"), row("X_Y")],
            auth: "token".into(),
            ..Default::default()
        };
        draft.env[0].secret = true;
        assert_eq!(
            validate(&draft, &["DEMO_ONE".into()], None),
            [
                "name-taken",
                "row-key-missing",
                "row-key-reserved",
                "row-key-duplicate",
                "row-secret-missing",
                "command-missing"
            ]
        );
        draft.env.clear();
        draft.command = "example".into();
        assert!(validate(&draft, &[], None).is_empty());
    }

    #[test]
    fn retained_reference_collisions_include_the_auth_field() {
        let mut draft = remote();
        let mut renamed = row("moved");
        renamed.secret = true;
        renamed.r#ref = Some("MCP_EXAMPLE_ONE_HEADER_OLD".into());
        draft.headers = vec![
            renamed,
            DraftRow {
                secret: true,
                value: " ".into(),
                ..row("old")
            },
        ];
        assert_eq!(validate(&draft, &[], None), ["row-key-duplicate"]);
        draft.headers.pop();
        draft.auth = "token".into();
        draft.token_ref = draft.headers[0].r#ref.clone();
        assert_eq!(validate(&draft, &[], None), ["row-key-duplicate"]);
        draft.token_ref = None;
        draft.headers.push(row(" Authorization "));
        assert_eq!(
            validate(&draft, &[], None),
            ["token-missing", "authorization-header"]
        );
        draft.token = " ".into(); // Nonempty marker; presence does not trim.
        assert_eq!(validate(&draft, &[], None), ["authorization-header"]);
    }

    #[test]
    fn remote_checks_name_bounds_protocol_and_existing_grant() {
        let mut draft = remote();
        draft.env.push(row(""));
        draft.name = "A".repeat(32);
        draft.auth = "oauth".into();
        assert_eq!(validate(&draft, &[], None), ["name-oauth"]);
        let previous = json!({"oauth":{"credentialKey":"example"}});
        assert!(validate(&draft, &[], Some(&previous)).is_empty());
        draft.name.push('a');
        draft.url = "ftp://example.invalid".into();
        assert_eq!(validate(&draft, &[], None), ["name-invalid", "url-invalid"]);
        draft.name = "a-1".into();
        draft.url = "/relative".into();
        assert_eq!(validate(&draft, &[], None), ["url-invalid"]);
    }
}
