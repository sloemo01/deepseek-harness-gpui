//! What the review page reads from the Host and which rows its list shows.
//!
//! Port of `review-lists.ts` and `review-store.ts` of
//! packages/experimental/client-ui-forge/src/client/review-page.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

use dsh_experimental_client_ui_forge::units::u044::types::{
    ChangeRequestRef, ChangeRequestSnapshot, ChangeRequestState, ChangeRequestUpdate, ChecksRollup,
    ForgeCommentAuthor, ForgeDescription, ForgeFailure, MergeMethod, Mergeability, ReviewDecision,
    ReviewVerdict,
};
use dsh_experimental_client_ui_forge::units::u050c::status::{
    ChangeRequestTone, ToneFacts, tone_of,
};
use dsh_util_text_search::units::u078a::SearchKeys;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A change request to merge once its requirements are met.
pub(super) fn auto_merge_request(method: MergeMethod, head: &str) -> Value {
    json!({"enabled": true, "method": method, "headSha": head})
}

/// One list of the signed-in user, in page order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Filter {
    ReviewRequested,
    Authored,
    Involved,
}

impl Filter {
    pub(super) const ALL: [Self; 3] = [Self::ReviewRequested, Self::Authored, Self::Involved];

    pub(super) fn title_key(self) -> &'static str {
        match self {
            Self::ReviewRequested => "reviewPage.section.reviewRequested",
            Self::Authored => "reviewPage.section.authored",
            Self::Involved => "reviewPage.section.involved",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Order {
    #[default]
    Updated,
    Newest,
    Oldest,
}

impl Order {
    pub(super) const ALL: [Self; 3] = [Self::Updated, Self::Newest, Self::Oldest];

    pub(super) fn label_key(self) -> &'static str {
        match self {
            Self::Updated => "reviewPage.order.updated",
            Self::Newest => "reviewPage.order.newest",
            Self::Oldest => "reviewPage.order.oldest",
        }
    }
}

/// The states in the order the menu offers them.
pub(super) const STATES: [ChangeRequestState; 3] = [
    ChangeRequestState::Open,
    ChangeRequestState::Merged,
    ChangeRequestState::Closed,
];

pub(super) fn state_key(state: ChangeRequestState) -> &'static str {
    match state {
        ChangeRequestState::Open => "change.state.open",
        ChangeRequestState::Merged => "change.state.merged",
        ChangeRequestState::Closed => "change.state.closed",
    }
}

pub(super) fn state_tone(state: ChangeRequestState) -> ChangeRequestTone {
    match state {
        ChangeRequestState::Open => ChangeRequestTone::Open,
        ChangeRequestState::Merged => ChangeRequestTone::Merged,
        ChangeRequestState::Closed => ChangeRequestTone::Closed,
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ViewerReview {
    pub(super) verdict: ReviewVerdict,
    pub(super) reviewed_sha: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct ViewerRequest {
    pub(super) team: Option<String>,
}

/// One listed change request.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Summary {
    pub(super) r#ref: ChangeRequestRef,
    pub(super) state: ChangeRequestState,
    pub(super) url: String,
    pub(super) title: String,
    pub(super) draft: bool,
    pub(super) author: Option<ForgeCommentAuthor>,
    pub(super) head_sha: String,
    pub(super) checks_rollup: ChecksRollup,
    pub(super) review_decision: ReviewDecision,
    pub(super) viewer_review: Option<ViewerReview>,
    pub(super) viewer_request: Option<ViewerRequest>,
    pub(super) updated_at: String,
    pub(super) created_at: String,
}

impl Summary {
    /// The time the lists are ordered by, which the item shows.
    pub(super) fn time(&self, order: Order) -> &str {
        if order == Order::Updated {
            &self.updated_at
        } else {
            &self.created_at
        }
    }

    pub(super) fn tone(&self) -> ChangeRequestTone {
        tone_of(Some(&ToneFacts {
            state: self.state,
            draft: self.draft,
            checks_rollup: self.checks_rollup,
            review_decision: self.review_decision,
            mergeability: Mergeability::Unknown,
        }))
    }

    /// The checks outcome the glyph marks.
    pub(super) fn checks(&self) -> Option<ChecksRollup> {
        (self.state == ChangeRequestState::Open && self.checks_rollup != ChecksRollup::None)
            .then_some(self.checks_rollup)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct List {
    pub(super) items: Option<Vec<Summary>>,
    pub(super) total: u64,
    pub(super) failure: Option<ForgeFailure>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct HostLists {
    pub(super) forge: String,
    pub(super) host: String,
    #[serde(default)]
    pub(super) sign_in: Option<String>,
    pub(super) lists: BTreeMap<Filter, List>,
}

/// One frame of `forgePanel/reviewLists`.
#[derive(Clone, Debug, Deserialize)]
pub(super) struct Frame {
    pub(super) hosts: Vec<HostLists>,
    pub(super) reading: bool,
}

/// One frame of `forgePanel/reviewChangeRequest`.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ReviewFrame {
    pub(super) r#ref: ChangeRequestRef,
    pub(super) forge: Option<ForgeDescription>,
    pub(super) update: Option<ChangeRequestUpdate>,
    pub(super) snapshot: Option<ChangeRequestSnapshot>,
    pub(super) review_revision: u64,
}

/// What kind of event one activity line tells.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(super) enum ActivityKind {
    Comment {
        body: String,
    },
    Review {
        verdict: ReviewVerdict,
        body: String,
        comments: u64,
    },
    Commit {
        sha: String,
        title: String,
    },
    Merged,
    Closed,
    Reopened,
    ReadyForReview,
    ConvertedToDraft,
    ForcePushed,
    AutoMergeEnabled,
    AutoMergeDisabled,
    ReviewRequested {
        reviewer: Option<String>,
    },
    Renamed {
        from: String,
        to: String,
    },
    Other {
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct ActivityItem {
    pub(super) at: String,
    pub(super) actor: Option<ForgeCommentAuthor>,
    #[serde(flatten)]
    pub(super) kind: ActivityKind,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Activity {
    pub(super) items: Vec<ActivityItem>,
    pub(super) truncated: bool,
    pub(super) viewer_can_comment: bool,
}

/// A line of the activity: one event, or a run of consecutive commits.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum ActivityLine<'a> {
    One(&'a ActivityItem),
    Commits(&'a [ActivityItem]),
}

pub(super) fn activity_lines(items: &[ActivityItem]) -> Vec<ActivityLine<'_>> {
    let commit = |item: &ActivityItem| matches!(item.kind, ActivityKind::Commit { .. });
    items
        .chunk_by(|left, right| commit(left) && commit(right))
        .map(|run| match run {
            [one] => ActivityLine::One(one),
            run => ActivityLine::Commits(run),
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Repository {
    pub(super) host: String,
    pub(super) owner: String,
    pub(super) name: String,
}

impl Repository {
    pub(super) fn path(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    fn key(&self) -> String {
        format!("{}\n{}/{}", self.host, self.owner, self.name).to_lowercase()
    }
}

/// What the reader narrowed the lists to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    Host(String),
    Repository(Repository),
}

impl Scope {
    pub(super) fn host(&self) -> &str {
        match self {
            Self::Host(host) => host,
            Self::Repository(repository) => &repository.host,
        }
    }

    pub(super) fn repository(&self) -> Option<&Repository> {
        match self {
            Self::Host(_) => None,
            Self::Repository(repository) => Some(repository),
        }
    }
}

/// One listed change request with the host that listed it.
#[derive(Clone, Debug)]
pub(super) struct Item {
    pub(super) summary: Summary,
    pub(super) host: String,
}

impl Item {
    pub(super) fn search_keys(&self) -> SearchKeys {
        let reference = &self.summary.r#ref;
        let mut fuzzy = vec![
            self.summary.title.clone(),
            format!("#{}", reference.number),
            format!(
                "{}/{}",
                reference.repository.owner, reference.repository.name
            ),
            self.host.clone(),
        ];
        fuzzy.extend(
            self.summary
                .author
                .as_ref()
                .map(|author| author.login.clone()),
        );
        SearchKeys {
            fuzzy: fuzzy.into_iter().map(Some).collect(),
            ..SearchKeys::default()
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Section {
    pub(super) filter: Filter,
    /// `None` before any host read the list.
    pub(super) items: Option<Vec<Item>>,
    pub(super) total: u64,
    pub(super) truncated: bool,
    /// Some host neither read the list nor failed to.
    pub(super) pending: bool,
}

fn millis(iso: &str) -> i64 {
    iso.parse::<jiff::Timestamp>()
        .map_or(i64::MIN, |at| at.as_millisecond())
}

/// One section per list some host offers, each in `order`.
pub(super) fn sections(
    frame: &Frame,
    direct_only: bool,
    host: Option<&str>,
    order: Order,
) -> Vec<Section> {
    let shown = |entry: &&HostLists| host.is_none_or(|host| entry.host == host);
    Filter::ALL
        .into_iter()
        .filter_map(|filter| {
            let mut section = Section {
                filter,
                items: None,
                total: 0,
                truncated: false,
                pending: false,
            };
            let mut offered = false;
            for entry in frame.hosts.iter().filter(shown) {
                let Some(list) = entry.lists.get(&filter) else {
                    continue;
                };
                offered = true;
                let Some(items) = &list.items else {
                    section.pending |= list.failure.is_none();
                    continue;
                };
                section.total += list.total;
                section.truncated |= list.total > items.len() as u64;
                let of_team = |summary: &&Summary| {
                    filter == Filter::ReviewRequested
                        && direct_only
                        && summary
                            .viewer_request
                            .as_ref()
                            .is_some_and(|request| request.team.is_some())
                };
                section.items.get_or_insert_default().extend(
                    items
                        .iter()
                        .filter(|summary| !of_team(summary))
                        .map(|summary| Item {
                            summary: summary.clone(),
                            host: entry.host.clone(),
                        }),
                );
            }
            if let Some(items) = &mut section.items {
                items.sort_by(|left, right| {
                    let by =
                        millis(left.summary.time(order)).cmp(&millis(right.summary.time(order)));
                    if order == Order::Oldest {
                        by
                    } else {
                        by.reverse()
                    }
                });
            }
            offered.then_some(section)
        })
        .collect()
}

/// A host whose latest read of some list failed.
#[derive(Clone, Debug)]
pub(super) struct HostFailure {
    pub(super) forge: String,
    pub(super) host: String,
    pub(super) failure: ForgeFailure,
    pub(super) sign_in: Option<String>,
}

/// Every failed host once, with the first failure among its lists.
pub(super) fn failures(frame: &Frame, host: Option<&str>) -> Vec<HostFailure> {
    frame
        .hosts
        .iter()
        .filter(|entry| host.is_none_or(|host| entry.host == host))
        .filter_map(|entry| {
            let failure = entry.lists.values().find_map(|list| list.failure.clone())?;
            Some(HostFailure {
                forge: entry.forge.clone(),
                host: entry.host.clone(),
                failure,
                sign_in: entry.sign_in.clone(),
            })
        })
        .collect()
}

fn summaries(frame: &Frame) -> impl Iterator<Item = (&str, &Summary)> {
    frame.hosts.iter().flat_map(|entry| {
        entry
            .lists
            .values()
            .flat_map(|list| list.items.iter().flatten())
            .map(|summary| (entry.host.as_str(), summary))
    })
}

/// Distinct repositories by host, then owner, then name.
pub(super) fn merge_repositories(groups: impl IntoIterator<Item = Repository>) -> Vec<Repository> {
    groups
        .into_iter()
        .map(|repository| (repository.key(), repository))
        .collect::<BTreeMap<_, _>>()
        .into_values()
        .collect()
}

pub(super) fn repositories(frame: &Frame) -> Vec<Repository> {
    merge_repositories(summaries(frame).map(|(host, summary)| Repository {
        host: host.to_owned(),
        owner: summary.r#ref.repository.owner.clone(),
        name: summary.r#ref.repository.name.clone(),
    }))
}

/// Distinct logins by name without regard to case.
pub(super) fn merge_authors(groups: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut authors: Vec<String> = groups
        .into_iter()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    authors.sort_by(
        |left, right| match left.to_lowercase().cmp(&right.to_lowercase()) {
            Ordering::Equal => left.cmp(right),
            order => order,
        },
    );
    authors
}

pub(super) fn authors(frame: &Frame) -> Vec<String> {
    merge_authors(
        summaries(frame)
            .filter_map(|(_, summary)| summary.author.as_ref().map(|author| author.login.clone())),
    )
}

/// Whether every list of every host came from a settled read.
pub(super) fn complete(frame: &Frame) -> bool {
    !frame.reading
        && frame
            .hosts
            .iter()
            .flat_map(|entry| entry.lists.values())
            .all(|list| list.items.is_some() && list.failure.is_none())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HintTone {
    Plain,
    Error,
    Success,
}

/// The one hint an open item shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Hint {
    pub(super) key: &'static str,
    pub(super) team: Option<String>,
    pub(super) tone: HintTone,
}

pub(super) fn hint(summary: &Summary, filter: Filter) -> Option<Hint> {
    let plain = |key, tone| {
        Some(Hint {
            key,
            team: None,
            tone,
        })
    };
    if summary.state != ChangeRequestState::Open {
        return None;
    }
    let review = summary.viewer_review.as_ref();
    let request = summary.viewer_request.as_ref();
    let verdict = review.map(|review| review.verdict);
    if verdict == Some(ReviewVerdict::ChangesRequested) && request.is_some() {
        return plain("reviewPage.hint.rerequested", HintTone::Error);
    }
    if let Some(team) = request.and_then(|request| request.team.clone()) {
        return Some(Hint {
            key: "reviewPage.hint.team",
            team: Some(team),
            tone: HintTone::Plain,
        });
    }
    if verdict == Some(ReviewVerdict::Approved)
        && review.and_then(|review| review.reviewed_sha.as_ref()) == Some(&summary.head_sha)
    {
        return plain("reviewPage.hint.approvedByYou", HintTone::Success);
    }
    if summary.draft {
        return plain("change.state.draft", HintTone::Plain);
    }
    match summary.review_decision {
        _ if filter != Filter::Authored => None,
        ReviewDecision::ChangesRequested => {
            plain("reviewPage.hint.changesRequested", HintTone::Error)
        }
        ReviewDecision::Approved => plain("reviewPage.hint.approved", HintTone::Success),
        _ => None,
    }
}

/// The search text as a change request URL to open, when it is one.
pub(super) fn pasted_url(query: &str) -> Option<String> {
    let text = query.trim();
    let scheme = text.split_once("://")?.0.to_lowercase();
    if !matches!(scheme.as_str(), "http" | "https") || text.contains(char::is_whitespace) {
        return None;
    }
    url::Url::parse(text).ok().map(String::from)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Summary,
    Changes,
    Chat,
}

/// What the reader chose on the page.
#[derive(Clone, Debug)]
pub(super) struct Choices {
    pub(super) selected: Option<String>,
    pub(super) tab: Tab,
    pub(super) list_hidden: bool,
    pub(super) status_hidden: bool,
    pub(super) folded: HashMap<Filter, bool>,
    pub(super) scope: Option<Scope>,
    /// Repositories and authors named by the lists of every repository and
    /// every author, which the menu offers while the lists are narrowed.
    pub(super) repositories: Vec<Repository>,
    pub(super) authors: Vec<String>,
    pub(super) states: Vec<ChangeRequestState>,
    pub(super) order: Order,
    pub(super) author: Option<String>,
    pub(super) direct_only: bool,
    pub(super) compact: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            selected: None,
            tab: Tab::Summary,
            list_hidden: false,
            status_hidden: false,
            folded: HashMap::new(),
            scope: None,
            repositories: Vec::new(),
            authors: Vec::new(),
            states: vec![ChangeRequestState::Open],
            order: Order::Updated,
            author: None,
            direct_only: false,
            compact: false,
        }
    }
}

impl Choices {
    /// Show or hide a state; the last one shown stays.
    pub(super) fn toggle_state(&mut self, state: ChangeRequestState) -> bool {
        let shown = self.states.contains(&state);
        if shown && self.states.len() == 1 {
            return false;
        }
        self.states = STATES
            .into_iter()
            .filter(|other| (*other == state) != self.states.contains(other))
            .collect();
        true
    }

    /// Whether the filter button marks that the lists are narrowed.
    pub(super) fn narrowed(&self) -> bool {
        self.scope.is_some()
            || self.direct_only
            || self.author.is_some()
            || self.states != [ChangeRequestState::Open]
    }

    /// Keep what lists of every repository and every author name.
    pub(super) fn remember(&mut self, frame: &Frame) {
        if self.scope.as_ref().and_then(Scope::repository).is_some() || self.author.is_some() {
            return;
        }
        let (repositories, authors) = (repositories(frame), authors(frame));
        if complete(frame) {
            self.repositories = repositories;
            self.authors = authors;
        } else {
            self.repositories = merge_repositories(self.repositories.drain(..).chain(repositories));
            self.authors = merge_authors(self.authors.drain(..).chain(authors));
        }
    }

    /// The arguments of the list stream. Choices that only filter or sort
    /// rows already read do not change them.
    pub(super) fn query(&self) -> Value {
        let repository = self.scope.as_ref().and_then(Scope::repository).map(|repository| {
            json!({"host": repository.host, "owner": repository.owner, "name": repository.name})
        });
        json!({"query": {
            "repository": repository,
            "states": self.states,
            "order": self.order,
            "author": self.author,
        }})
    }
}

/// A description with its HTML images as Markdown images and each attachment
/// address replaced by the URL the host signed for it.
pub(super) fn description_markdown(body: &str, images: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some((at, tag)) = next_image(rest) {
        out.push_str(&rest[..at]);
        match attribute(tag, "src") {
            Some(source) => {
                let alt = attribute(tag, "alt")
                    .unwrap_or_default()
                    .replace(['[', ']'], "");
                out.push_str(&format!("![{alt}]({source})"));
            }
            None => out.push_str(tag),
        }
        rest = &rest[at + tag.len()..];
    }
    out.push_str(rest);
    for (address, signed) in images {
        out = out.replace(address, signed);
    }
    out
}

/// The next `<img …>` tag and where it starts.
fn next_image(text: &str) -> Option<(usize, &str)> {
    let lower = text.to_ascii_lowercase();
    let at = lower.match_indices("<img").map(|(at, _)| at).find(|at| {
        lower[at + 4..]
            .chars()
            .next()
            .is_some_and(|next| next.is_whitespace() || next == '/')
    })?;
    let mut quote = None;
    for (offset, character) in text[at..].char_indices() {
        match (quote, character) {
            (Some(open), _) if character == open => quote = None,
            (None, '"' | '\'') => quote = Some(character),
            (None, '>') => return Some((at, &text[at..at + offset + 1])),
            _ => {}
        }
    }
    None
}

/// The quoted value of one attribute of a tag.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    lower.match_indices(name).find_map(|(at, _)| {
        let named = lower[..at].ends_with(char::is_whitespace);
        let value = tag[at + name.len()..]
            .trim_start()
            .strip_prefix('=')?
            .trim_start();
        let quote = value
            .chars()
            .next()
            .filter(|quote| matches!(quote, '"' | '\''))?;
        named.then_some(value[1..].split(quote).next()?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(number: u64, over: Value) -> Value {
        let mut value = json!({
            "ref": {"repository": {"forge": "mock", "host": "code.example.com", "owner": "acme",
                "name": "greeter"}, "number": number},
            "state": "open", "url": format!("https://code.example.com/acme/greeter/{number}"),
            "title": format!("Change {number}"), "draft": false,
            "author": {"login": "robin", "avatarUrl": null, "bot": false}, "headSha": "abc",
            "checksRollup": "none", "reviewDecision": "none", "viewerReview": null,
            "viewerRequest": null, "updatedAt": format!("2026-12-{number:02}T10:00:00Z"),
            "createdAt": format!("2026-11-{:02}T10:00:00Z", 30 - number),
        });
        for (key, over) in over.as_object().unwrap() {
            value[key] = over.clone();
        }
        value
    }

    fn frame(host: &str, lists: Value, reading: bool) -> Frame {
        serde_json::from_value(json!({"reading": reading, "hosts": [
            {"forge": "mock", "host": host, "viewer": "robin", "signIn": null, "lists": lists},
        ]}))
        .unwrap()
    }

    fn list(items: Value, total: u64) -> Value {
        json!({"items": items, "total": total, "fetchedAt": 1, "failure": null})
    }

    fn numbers(section: &Section) -> Vec<u64> {
        let items = section.items.as_deref().unwrap_or_default();
        items.iter().map(|item| item.summary.r#ref.number).collect()
    }

    #[test]
    fn sections_follow_page_order_sort_and_team_requests() {
        let lists = json!({
            "authored": list(json!([summary(3, json!({}))]), 4),
            "review-requested": list(json!([
                summary(1, json!({})),
                summary(2, json!({"viewerRequest": {"team": "acme/core"}})),
            ]), 2),
        });
        let frame = frame("code.example.com", lists, false);
        let shown = sections(&frame, false, None, Order::Updated);
        assert_eq!(shown[0].filter, Filter::ReviewRequested);
        assert_eq!(numbers(&shown[0]), [2, 1]);
        assert!(!shown[0].truncated && shown[1].truncated && shown[1].total == 4);
        assert_eq!(
            numbers(&sections(&frame, true, None, Order::Updated)[0]),
            [1]
        );
        // Change 1 was created last and change 2 before it.
        assert_eq!(
            numbers(&sections(&frame, false, None, Order::Newest)[0]),
            [1, 2]
        );
        assert_eq!(
            numbers(&sections(&frame, false, None, Order::Oldest)[0]),
            [2, 1]
        );
        assert!(sections(&frame, false, Some("other.example.com"), Order::Updated).is_empty());
    }

    #[test]
    fn an_unread_list_is_pending_until_it_fails() {
        let unread = |failure: Value| {
            let lists = json!({"authored": {"items": null, "total": 0, "failure": failure}});
            frame("code.example.com", lists, true)
        };
        let pending = unread(Value::Null);
        assert!(sections(&pending, false, None, Order::Updated)[0].pending);
        assert!(failures(&pending, None).is_empty());
        let failed = unread(json!({"code": "tool-missing", "message": "no gh"}));
        assert!(!sections(&failed, false, None, Order::Updated)[0].pending);
        assert_eq!(failures(&failed, None)[0].failure.message, "no gh");
    }

    #[test]
    fn hints_name_the_most_urgent_step() {
        let read = |over| serde_json::from_value::<Summary>(summary(1, over)).unwrap();
        let key = |over, filter| hint(&read(over), filter).map(|hint| hint.key);
        let asked = json!({"viewerRequest": {"team": "acme/core"},
            "viewerReview": {"verdict": "changes-requested", "reviewedSha": "old"}});
        assert_eq!(
            key(asked, Filter::ReviewRequested),
            Some("reviewPage.hint.rerequested")
        );
        let approved =
            |sha: &str| json!({"viewerReview": {"verdict": "approved", "reviewedSha": sha}});
        assert_eq!(
            key(approved("abc"), Filter::Involved),
            Some("reviewPage.hint.approvedByYou")
        );
        assert_eq!(key(approved("old"), Filter::Involved), None);
        let decided = json!({"reviewDecision": "approved"});
        assert_eq!(
            key(decided.clone(), Filter::Authored),
            Some("reviewPage.hint.approved")
        );
        assert_eq!(key(decided, Filter::Involved), None);
        assert_eq!(
            key(json!({"draft": true, "state": "closed"}), Filter::Authored),
            None
        );
    }

    #[test]
    fn a_partial_read_adds_choices_and_a_complete_one_replaces_them() {
        let lists = |number| json!({"authored": list(json!([summary(number, json!({}))]), 1)});
        let mut choices = Choices::default();
        choices.repositories = vec![Repository {
            host: "code.example.com".into(),
            owner: "Acme".into(),
            name: "website".into(),
        }];
        choices.remember(&frame("code.example.com", lists(1), true));
        assert_eq!(choices.repositories.len(), 2);
        choices.remember(&frame("code.example.com", lists(1), false));
        assert_eq!(choices.repositories.len(), 1);
        assert_eq!(choices.authors, ["robin"]);
        choices.author = Some("sam".into());
        choices.remember(&frame("other.example.com", lists(1), false));
        assert_eq!(choices.repositories[0].host, "code.example.com");
    }

    #[test]
    fn one_state_always_shows() {
        let mut choices = Choices::default();
        assert!(!choices.toggle_state(ChangeRequestState::Open));
        assert!(choices.toggle_state(ChangeRequestState::Closed));
        assert_eq!(
            choices.states,
            [ChangeRequestState::Open, ChangeRequestState::Closed]
        );
        assert!(choices.narrowed());
        assert!(choices.toggle_state(ChangeRequestState::Open));
        assert_eq!(choices.query()["query"]["states"], json!(["closed"]));
    }

    #[test]
    fn only_a_whole_http_address_opens() {
        assert_eq!(
            pasted_url("  HTTPS://code.example.com/a/b/1 ").as_deref(),
            Some("https://code.example.com/a/b/1")
        );
        assert_eq!(pasted_url("see https://code.example.com"), None);
        assert_eq!(pasted_url("ftp://code.example.com"), None);
    }

    #[test]
    fn descriptions_show_html_images_and_signed_addresses() {
        let body = "a <IMG width='3' src=\"https://x/a.png\" alt='b [c]'/> <imgx> <img alt=\"n\">";
        let images = HashMap::from([("https://x/a.png".to_owned(), "https://s/1".to_owned())]);
        assert_eq!(
            description_markdown(body, &images),
            "a ![b c](https://s/1) <imgx> <img alt=\"n\">"
        );
    }

    #[test]
    fn consecutive_commits_share_a_line() {
        let item = |kind: Value| {
            let mut value = json!({"at": "2026-12-01T00:00:00Z", "actor": null});
            for (key, field) in kind.as_object().unwrap() {
                value[key] = field.clone();
            }
            serde_json::from_value::<ActivityItem>(value).unwrap()
        };
        let commit = || item(json!({"kind": "commit", "sha": "a", "title": "t"}));
        let items = [
            commit(),
            item(json!({"kind": "force-pushed"})),
            commit(),
            commit(),
            item(json!({"kind": "review-requested", "reviewer": null})),
            item(json!({"kind": "merged"})),
        ];
        let lines = activity_lines(&items);
        assert_eq!(lines.len(), 5);
        assert!(matches!(lines[2], ActivityLine::Commits(run) if run.len() == 2));
    }
}
