//! `glab` command rule that binds merge requests to a Session through
//! `forge-session`.
//!
//! The rule mirrors `packages/experimental/forge-gitlab/src/commands.ts`: which
//! subcommands create or reference a merge request, which options consume a
//! value, and how a command's operands name one merge request.

use dsh_experimental_forge_session::units::u082a::{
    ForgeCommandArguments, ForgeCommandGroup, ForgeCommandKind, ForgeCommandRule,
    ForgeCommandSelection,
};

/// Options of `glab mr view`, `glab mr update`, and `glab mr checkout` that take a value.
const REFERENCE_VALUE_OPTIONS: &[&str] = &[
    "--repo",
    "-R",
    "--jq",
    "--output",
    "-F",
    "--page",
    "-p",
    "--per-page",
    "-P",
    "--assignee",
    "-a",
    "--description",
    "-d",
    "--label",
    "-l",
    "--milestone",
    "-m",
    "--reviewer",
    "--target-branch",
    "--title",
    "-t",
    "--unlabel",
    "-u",
    "--branch",
    "-b",
    "--set-upstream-to",
];

/// Options of `glab mr view` that consume no value.
const REFERENCE_FLAG_OPTIONS: &[&str] = &[
    "--comments",
    "-c",
    "--resolved",
    "--system-logs",
    "-s",
    "--unresolved",
    "--web",
    "-w",
    "--draft",
    "--fill",
    "-f",
    "--fill-commit-body",
    "--lock-discussion",
    "--ready",
    "-r",
    "--remove-source-branch",
    "--squash-before-merge",
    "--unassign",
    "--unlock-discussion",
    "--wip",
    "--yes",
    "-y",
    "--force",
];

/// Options of `glab api` that take a value.
const API_VALUE_OPTIONS: &[&str] = &[
    "--hostname",
    "--method",
    "-X",
    "--field",
    "-F",
    "--raw-field",
    "-f",
    "--form",
    "--header",
    "-H",
    "--input",
    "--output",
];

/// Options of `glab api` that consume no value.
const API_FLAG_OPTIONS: &[&str] = &["--include", "-i", "--paginate", "--silent"];

fn group(subcommands: &[&[&str]], values: &[&str], flags: &[&str]) -> ForgeCommandGroup {
    ForgeCommandGroup {
        subcommands: subcommands
            .iter()
            .map(|sequence| sequence.iter().map(|word| (*word).to_owned()).collect())
            .collect(),
        value_options: values.iter().map(|option| (*option).to_owned()).collect(),
        flag_options: flags.iter().map(|option| (*option).to_owned()).collect(),
    }
}

/// The rule `glab` registers with `forgeSession`.
pub fn glab_command_rule() -> ForgeCommandRule {
    ForgeCommandRule {
        id: "glab".into(),
        version: 2,
        executable: "glab".into(),
        creates: [["mr", "create"], ["mr", "new"]]
            .into_iter()
            .map(|sequence| sequence.iter().map(|word| (*word).to_owned()).collect())
            .collect(),
        references: group(
            &[&["mr", "view"], &["mr", "update"], &["mr", "checkout"]],
            REFERENCE_VALUE_OPTIONS,
            REFERENCE_FLAG_OPTIONS,
        ),
        api_requests: group(&[&["api"]], API_VALUE_OPTIONS, API_FLAG_OPTIONS),
        change_request_path: r"\/-\/merge_requests\/\d+".into(),
        url_members: vec!["web_url".into()],
        select: Box::new(select),
    }
}

fn select(arguments: &ForgeCommandArguments) -> Option<ForgeCommandSelection> {
    match arguments.kind {
        ForgeCommandKind::Reference => select_merge_request(arguments),
        ForgeCommandKind::ApiRequest => select_api_merge_request(arguments),
    }
}

fn last_value<'a>(values: &'a [(String, String)], options: &[&str]) -> Option<&'a str> {
    values
        .iter()
        .rev()
        .find(|(option, _)| options.contains(&option.as_str()))
        .map(|(_, value)| value.as_str())
}

fn host_is_valid(host: &str) -> bool {
    let mut parts = host.split(':');
    let Some(name) = parts.next() else {
        return false;
    };
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
    {
        return false;
    }
    match (parts.next(), parts.next()) {
        (None, None) => true,
        (Some(port), None) => !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()),
        _ => false,
    }
}

/// A `.`, `..`, or `-` segment, which no project path has.
fn has_dot_segment(path: &str) -> bool {
    path.split('/')
        .any(|segment| matches!(segment, "." | ".." | "-"))
}

/// Whether a segment of a project path is allowed.
fn valid_project_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
}

/// Split one project path, rejecting empty and dot segments.
fn valid_project_path(path: &str) -> bool {
    path.split('/').count() >= 2
        && path.split('/').all(valid_project_segment)
        && !has_dot_segment(path)
}

/// A `glab mr` reference: a merge request URL, or a number plus `--repo`.
fn select_merge_request(arguments: &ForgeCommandArguments) -> Option<ForgeCommandSelection> {
    let [selector] = arguments.operands.as_slice() else {
        return None;
    };
    if let Some(url) = merge_request_url(selector) {
        return Some(ForgeCommandSelection::Url(url));
    }
    if selector.is_empty()
        || !selector.bytes().all(|byte| byte.is_ascii_digit())
        || selector.starts_with('0')
    {
        return None;
    }
    let repository = last_value(&arguments.values, &["--repo", "-R"])?;
    if let Some((host, path)) = project_url(repository) {
        return Some(ForgeCommandSelection::Url(format!(
            "https://{host}/{path}/-/merge_requests/{selector}"
        )));
    }
    Some(ForgeCommandSelection::Lookup(vec![
        selector.to_owned(),
        repository.to_owned(),
    ]))
}

/// A `glab api` REST path that names one merge request.
fn select_api_merge_request(arguments: &ForgeCommandArguments) -> Option<ForgeCommandSelection> {
    let [endpoint] = arguments.operands.as_slice() else {
        return None;
    };
    let (url_host, encoded, iid) = split_api_merge_request(endpoint)?;
    if encoded == ":fullpath" || encoded == ":id" {
        return Some(ForgeCommandSelection::Lookup(vec![iid.to_owned()]));
    }
    let path = percent_decode(encoded)?;
    if !valid_project_path(&path) {
        return None;
    }
    let host = url_host.or_else(|| last_value(&arguments.values, &["--hostname"]));
    Some(match host {
        None => ForgeCommandSelection::Lookup(vec![iid.to_owned(), path]),
        Some(host) if host_is_valid(host) => ForgeCommandSelection::Url(format!(
            "https://{host}/{path}/-/merge_requests/{iid}"
        )),
        Some(_) => return None,
    })
}

/// The merge request URL a selector names, ignoring its trailing page, query, and fragment.
fn merge_request_url(selector: &str) -> Option<String> {
    let (scheme, rest) = selector.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let path = rest.split(['?', '#']).next()?;
    let (_, tail) = path.split_once("/-/merge_requests/")?;
    let (number, _) = match tail.split_once('/') {
        Some((number, rest)) => (number, Some(rest)),
        None => (tail, None),
    };
    if number.is_empty()
        || !number.bytes().all(|byte| byte.is_ascii_digit())
        || number.starts_with('0')
    {
        return None;
    }
    let prefix = &path[..path.len() - tail.len()];
    Some(format!("{scheme}://{prefix}{number}"))
}

/// Split `<scheme>://<host>/<path>` into its host and project path.
fn project_url(repository: &str) -> Option<(&str, &str)> {
    let rest = repository
        .strip_prefix("https://")
        .or_else(|| repository.strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/')?;
    if !host_is_valid(host) {
        return None;
    }
    let path = path.strip_suffix('/').unwrap_or(path);
    let path = path.strip_suffix(".git").unwrap_or(path);
    valid_project_path(path).then_some((host, path))
}

/// Split `<url>/api/v4/projects/<project>/merge_requests/<iid>` or its REST form.
fn split_api_merge_request(endpoint: &str) -> Option<(Option<&str>, &str, &str)> {
    let endpoint = endpoint.split(['?', '#']).next()?;
    let (url_host, rest) = match endpoint.split_once("://") {
        Some((scheme, path)) => {
            if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
                return None;
            }
            let (host, path) = path.split_once('/')?;
            (Some(host), path.strip_prefix("api/v4/")?)
        }
        None => {
            let path = endpoint.strip_prefix('/').unwrap_or(endpoint);
            (None, path.strip_prefix("api/v4/").unwrap_or(path))
        }
    };
    let rest = rest.strip_prefix("projects/")?;
    let (encoded, rest) = rest.split_once('/')?;
    let iid = rest.strip_prefix("merge_requests/")?;
    let iid = iid.split('/').next()?;
    if encoded.is_empty()
        || iid.is_empty()
        || !iid.bytes().all(|byte| byte.is_ascii_digit())
        || iid.starts_with('0')
    {
        return None;
    }
    Some((url_host, encoded, iid))
}

/// Percent-decode one project path, rejecting malformed or non-UTF-8 escapes.
fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = value.get(index + 1..index + 3)?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(operands: &[&str], values: &[(&str, &str)]) -> ForgeCommandArguments {
        ForgeCommandArguments {
            kind: ForgeCommandKind::Reference,
            subcommand: vec!["mr".into(), "view".into()],
            operands: operands.iter().map(|operand| (*operand).to_owned()).collect(),
            values: values
                .iter()
                .map(|(option, value)| ((*option).to_owned(), (*value).to_owned()))
                .collect(),
        }
    }

    fn api(operands: &[&str], values: &[(&str, &str)]) -> ForgeCommandArguments {
        ForgeCommandArguments {
            kind: ForgeCommandKind::ApiRequest,
            subcommand: vec!["api".into()],
            operands: operands.iter().map(|operand| (*operand).to_owned()).collect(),
            values: values
                .iter()
                .map(|(option, value)| ((*option).to_owned(), (*value).to_owned()))
                .collect(),
        }
    }

    #[test]
    fn the_rule_is_valid_for_forge_session() {
        dsh_experimental_forge_session::units::u082a::validate_rule(&glab_command_rule())
            .expect("the glab rule is well formed");
    }

    #[test]
    fn a_merge_request_url_selects_itself() {
        assert_eq!(
            select(&reference(
                &["https://gitlab.example.test/group/sub/app/-/merge_requests/6/files#x"],
                &[],
            )),
            Some(ForgeCommandSelection::Url(
                "https://gitlab.example.test/group/sub/app/-/merge_requests/6".into()
            ))
        );
    }

    #[test]
    fn a_number_with_a_project_url_selects_its_host() {
        assert_eq!(
            select(&reference(
                &["6"],
                &[("--repo", "https://GitLab.Example.test/group/sub/app.git")]
            )),
            Some(ForgeCommandSelection::Url(
                "https://GitLab.Example.test/group/sub/app/-/merge_requests/6".into()
            ))
        );
        // Any other repository form needs the CLI's own host resolution.
        assert_eq!(
            select(&reference(&["6"], &[("-R", "group/sub/app")])),
            Some(ForgeCommandSelection::Lookup(vec![
                "6".into(),
                "group/sub/app".into()
            ]))
        );
    }

    #[test]
    fn a_reference_without_a_repository_names_nothing() {
        assert_eq!(select(&reference(&["6"], &[])), None);
        assert_eq!(
            select(&reference(&["0"], &[("--repo", "group/sub/app")])),
            None
        );
    }

    #[test]
    fn an_api_path_decodes_the_project_and_selects_the_merge_request() {
        assert_eq!(
            select(&api(
                &["projects/group%2Fapp/merge_requests/7/changes"],
                &[("--hostname", "gitlab.com")]
            )),
            Some(ForgeCommandSelection::Url(
                "https://gitlab.com/group/app/-/merge_requests/7".into()
            ))
        );
        assert_eq!(
            select(&api(&["/api/v4/projects/:fullpath/merge_requests/7"], &[])),
            Some(ForgeCommandSelection::Lookup(vec!["7".into()]))
        );
        assert_eq!(
            select(&api(&["projects/group%2Fapp/merge_requests/7"], &[])),
            Some(ForgeCommandSelection::Lookup(vec![
                "7".into(),
                "group/app".into()
            ]))
        );
        assert_eq!(
            select(&api(&["projects/group%2Fapp/merge_requests/7"], &[("--hostname", "../nope")])),
            None
        );
        assert_eq!(select(&api(&["projects/group%2Fapp/issues/7"], &[])), None);
    }

    #[test]
    fn dot_segments_and_malformed_escapes_are_refused() {
        assert!(!valid_project_path("group/../app"));
        assert!(!valid_project_path("group/-/app"));
        assert!(valid_project_path("group/sub/app"));
        assert_eq!(percent_decode("group%2Fapp"), Some("group/app".into()));
        assert_eq!(percent_decode("group%2"), None);
        assert_eq!(percent_decode("group%FF"), None);
    }
}
