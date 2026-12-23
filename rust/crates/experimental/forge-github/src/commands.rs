//! `gh` command rule that binds pull requests to a Session through
//! `forge-session`.
//!
//! The rule mirrors `packages/experimental/forge-github/src/commands.ts`: which
//! subcommands create or reference a pull request, which options consume a
//! value, and how a command's operands name one pull request.

use std::collections::HashSet;

use dsh_experimental_forge_session::units::u082a::{
    ForgeCommandArguments, ForgeCommandGroup, ForgeCommandKind, ForgeCommandRule,
    ForgeCommandSelection,
};

/// Options of `gh pr view`, `gh pr edit`, and `gh pr checkout` that take a value.
const REFERENCE_VALUE_OPTIONS: &[&str] = &[
    "--repo",
    "-R",
    "--json",
    "--jq",
    "-q",
    "--template",
    "-t",
    "--title",
    "--body",
    "-b",
    "--body-file",
    "-F",
    "--base",
    "-B",
    "--add-assignee",
    "--add-label",
    "--add-project",
    "--add-reviewer",
    "--milestone",
    "-m",
    "--remove-assignee",
    "--remove-label",
    "--remove-project",
    "--remove-reviewer",
    "--branch",
];

/// Options of `gh pr view` that consume no value.
const REFERENCE_FLAG_OPTIONS: &[&str] = &[
    "--comments",
    "-c",
    "--web",
    "-w",
    "--detach",
    "-d",
    "--force",
    "-f",
    "--recurse-submodules",
    "--remove-milestone",
];

/// Options of `gh api` that take a value.
const API_VALUE_OPTIONS: &[&str] = &[
    "--hostname",
    "--method",
    "-X",
    "--field",
    "-F",
    "--raw-field",
    "-f",
    "--header",
    "-H",
    "--input",
    "--jq",
    "-q",
    "--template",
    "-t",
    "--preview",
    "-p",
    "--cache",
];

/// Options of `gh api` that consume no value.
const API_FLAG_OPTIONS: &[&str] = &[
    "--include",
    "-i",
    "--paginate",
    "--slurp",
    "--silent",
    "--verbose",
    "--allow-escape-sequences",
];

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

/// The rule `gh` registers with `forgeSession`.
pub fn gh_command_rule() -> ForgeCommandRule {
    ForgeCommandRule {
        id: "gh".into(),
        version: 2,
        executable: "gh".into(),
        creates: [["pr", "create"], ["pr", "new"]]
            .into_iter()
            .map(|sequence| sequence.iter().map(|word| (*word).to_owned()).collect())
            .collect(),
        references: group(
            &[&["pr", "view"], &["pr", "edit"], &["pr", "checkout"]],
            REFERENCE_VALUE_OPTIONS,
            REFERENCE_FLAG_OPTIONS,
        ),
        api_requests: group(&[&["api"]], API_VALUE_OPTIONS, API_FLAG_OPTIONS),
        change_request_path: r"\/pull\/\d+".into(),
        url_members: vec!["url".into()],
        select: Box::new(select),
    }
}

fn select(arguments: &ForgeCommandArguments) -> Option<ForgeCommandSelection> {
    match arguments.kind {
        ForgeCommandKind::Reference => select_pull_request(arguments),
        ForgeCommandKind::ApiRequest => select_api_pull_request(arguments),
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
        (Some(port), None) => {
            !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit())
        }
        _ => false,
    }
}

/// A `gh pr` reference: a pull request URL, or a number plus `--repo`.
fn select_pull_request(arguments: &ForgeCommandArguments) -> Option<ForgeCommandSelection> {
    let [selector] = arguments.operands.as_slice() else {
        return None;
    };
    if let Some(url) = pull_request_url(selector) {
        return Some(ForgeCommandSelection::Url(url));
    }
    if selector.is_empty()
        || !selector.bytes().all(|byte| byte.is_ascii_digit())
        || selector.starts_with('0')
    {
        return None;
    }
    let repository = last_value(&arguments.values, &["--repo", "-R"])?;
    let (host, owner, name) = split_repository(repository)?;
    match host {
        Some(host) if host_is_valid(host) => Some(ForgeCommandSelection::Url(format!(
            "https://{host}/{owner}/{name}/pull/{selector}"
        ))),
        _ => Some(ForgeCommandSelection::Lookup(vec![
            selector.to_owned(),
            format!("{owner}/{name}"),
        ])),
    }
}

/// A `gh api` REST path that names one pull request.
fn select_api_pull_request(arguments: &ForgeCommandArguments) -> Option<ForgeCommandSelection> {
    let [endpoint] = arguments.operands.as_slice() else {
        return None;
    };
    let (owner, name, number) = split_api_pull(endpoint)?;
    if (owner, name) == ("{owner}", "{repo}") || (owner, name) == (":owner", ":repo") {
        return Some(ForgeCommandSelection::Lookup(vec![number.to_owned()]));
    }
    let host = last_value(&arguments.values, &["--hostname"]);
    Some(match host {
        Some(host) if host_is_valid(host) => ForgeCommandSelection::Url(format!(
            "https://{host}/{owner}/{name}/pull/{number}"
        )),
        _ => ForgeCommandSelection::Lookup(vec![number.to_owned(), format!("{owner}/{name}")]),
    })
}

/// The pull request URL a selector names, ignoring its trailing page, query, and fragment.
fn pull_request_url(selector: &str) -> Option<String> {
    let (scheme, rest) = selector.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let path = rest.split(['?', '#']).next()?;
    let segments: Vec<&str> = path.split('/').collect();
    if segments.len() < 5 {
        return None;
    }
    let [host, owner, name, kind, number, ..] = segments.as_slice() else {
        return None;
    };
    if host.is_empty() || owner.is_empty() || name.is_empty() || *kind != "pull" {
        return None;
    }
    if number.is_empty()
        || !number.bytes().all(|byte| byte.is_ascii_digit())
        || number.starts_with('0')
    {
        return None;
    }
    Some(format!("{scheme}://{host}/{owner}/{name}/pull/{number}"))
}

/// Split `[host/]owner/name`, ignoring a `https://` prefix and a `.git` suffix.
fn split_repository(repository: &str) -> Option<(Option<&str>, &str, &str)> {
    let repository = repository
        .strip_prefix("https://")
        .or_else(|| repository.strip_prefix("http://"))
        .unwrap_or(repository);
    let repository = repository.strip_suffix(".git").unwrap_or(repository);
    let mut parts: Vec<&str> = repository.split('/').collect();
    if parts.len() == 2 {
        parts.insert(0, "");
    }
    if parts.len() != 3 {
        return None;
    }
    let host = (!parts[0].is_empty()).then_some(parts[0]);
    let owner = parts[1];
    let name = parts[2];
    if owner.is_empty() || name.is_empty() || name == "." || name == ".." {
        return None;
    }
    Some((host, owner, name))
}

/// Split `/repos/<owner>/<name>/pulls/<number>` from a `gh api` operand.
fn split_api_pull(endpoint: &str) -> Option<(&str, &str, &str)> {
    let endpoint = endpoint.split(['?', '#']).next()?;
    let mut parts = endpoint.trim_start_matches('/').split('/');
    if parts.next()? != "repos" {
        return None;
    }
    let owner = parts.next()?;
    let name = parts.next()?;
    if parts.next()? != "pulls" {
        return None;
    }
    let number = parts.next()?;
    if owner.is_empty()
        || name.is_empty()
        || number.is_empty()
        || !number.bytes().all(|byte| byte.is_ascii_digit())
        || number.starts_with('0')
    {
        return None;
    }
    Some((owner, name, number))
}

/// Every parser above is exercised by the plugin tests; this keeps the option
/// tables in one place for the rule validation.
pub(crate) fn reference_options() -> HashSet<&'static str> {
    REFERENCE_VALUE_OPTIONS
        .iter()
        .chain(REFERENCE_FLAG_OPTIONS)
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(operands: &[&str], values: &[(&str, &str)]) -> ForgeCommandArguments {
        ForgeCommandArguments {
            kind: ForgeCommandKind::Reference,
            subcommand: vec!["pr".into(), "view".into()],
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
        dsh_experimental_forge_session::units::u082a::validate_rule(&gh_command_rule())
            .expect("the gh rule is well formed");
    }

    #[test]
    fn a_pull_request_url_selects_itself() {
        let selection = select(&reference(
            &["https://GitHub.com/octo/demo/pull/12/files#x"],
            &[],
        ));
        assert_eq!(
            selection,
            Some(ForgeCommandSelection::Url(
                "https://GitHub.com/octo/demo/pull/12".into()
            ))
        );
    }

    #[test]
    fn a_number_with_repo_selects_the_command_host() {
        assert_eq!(
            select(&reference(&["7"], &[("--repo", "ghe.corp.example/octo/demo.git")])),
            Some(ForgeCommandSelection::Url(
                "https://ghe.corp.example/octo/demo/pull/7".into()
            ))
        );
        // A repository without a host needs the command's host, which is a lookup.
        assert_eq!(
            select(&reference(&["7"], &[("-R", "octo/demo")])),
            Some(ForgeCommandSelection::Lookup(vec![
                "7".into(),
                "octo/demo".into()
            ]))
        );
    }

    #[test]
    fn a_reference_without_a_repository_names_nothing() {
        assert_eq!(select(&reference(&["7"], &[])), None);
        assert_eq!(select(&reference(&["0"], &[("--repo", "octo/demo")])), None);
        assert_eq!(
            select(&reference(&["7", "8"], &[("--repo", "octo/demo")])),
            None
        );
    }

    #[test]
    fn an_api_path_selects_the_pull_request_it_names() {
        assert_eq!(
            select(&api(
                &["repos/octo/demo/pulls/7/files"],
                &[("--hostname", "github.com")]
            )),
            Some(ForgeCommandSelection::Url(
                "https://github.com/octo/demo/pull/7".into()
            ))
        );
        assert_eq!(
            select(&api(&["/repos/{owner}/{repo}/pulls/7"], &[])),
            Some(ForgeCommandSelection::Lookup(vec!["7".into()]))
        );
        assert_eq!(
            select(&api(&["repos/octo/demo/pulls/7"], &[])),
            Some(ForgeCommandSelection::Lookup(vec![
                "7".into(),
                "octo/demo".into()
            ]))
        );
        assert_eq!(select(&api(&["repos/octo/demo/issues/7"], &[])), None);
    }

    #[test]
    fn the_option_tables_name_no_option_twice() {
        assert!(!REFERENCE_VALUE_OPTIONS
            .iter()
            .any(|option| REFERENCE_FLAG_OPTIONS.contains(option)));
        assert!(!API_VALUE_OPTIONS
            .iter()
            .any(|option| API_FLAG_OPTIONS.contains(option)));
        assert!(reference_options().contains("--repo"));
    }
}
