//! The order of sidebar sessions and workspaces.
//!
//! Session order belongs to this browser and is saved with the view options,
//! per workspace and for the list without groups. The Host keeps the order of
//! the workspaces.

use std::collections::{HashMap, HashSet};

use dsh_client_ui_core::workspace::model::SessionSummary as Summary;
use dsh_client_ui_core::workspace::tree::{SessionRowState, reconcile_manual_order};
use gpui::{Context, Window};
use serde_json::json;

use super::sessions::SessionSummary;
use super::sidebar_view::{GroupBy, OrderBy};
use super::{Hero, Workspace};
use crate::transport;

/// Saved session ids by workspace id, [`UNGROUPED`] or [`FLAT`].
pub(super) type SessionOrders = HashMap<String, Vec<String>>;

/// Sessions outside every workspace.
pub(super) const UNGROUPED: &str = "";
/// The list without groups.
pub(super) const FLAT: &str = "__flat_session_order__";

/// `saved` behind the sessions of `ids` it lacks, which were created since it
/// was saved, here or in another window. `ids` is newest first. Archived
/// sessions are left out and stay last.
fn new_sessions_first(
    ids: &[String],
    saved: &[String],
    archived: impl Fn(&str) -> bool,
) -> Vec<String> {
    ids.iter()
        .filter(|id| !saved.contains(id) && !archived(id))
        .chain(saved)
        .cloned()
        .collect()
}

/// Chats by the workspace that lists them, or else the one of their folder:
/// the groups a plugin makes have no folder.
pub(super) fn by_workspace<'a>(
    workspaces: &'a [Workspace],
    rows: impl Iterator<Item = &'a SessionSummary>,
) -> HashMap<&'a str, Vec<&'a SessionSummary>> {
    let mut places = HashMap::new();
    for workspace in workspaces {
        for key in workspace.session_ids.iter().chain([&workspace.path]) {
            places.entry(key.as_str()).or_insert(workspace.workspace_id.as_str());
        }
    }
    let mut groups: HashMap<_, Vec<_>> = HashMap::new();
    for row in rows {
        let place = places.get(row.session_id.as_ref()).or_else(|| places.get(row.cwd.as_deref()?));
        groups.entry(place.copied().unwrap_or(UNGROUPED)).or_default().push(row);
    }
    groups
}

impl Hero {
    fn account_rows(&self, account: &str) -> Vec<&SessionSummary> {
        if account == FLAT {
            return self.sessions.items.iter().collect();
        }
        by_workspace(&self.workspaces, self.sessions.items.iter()).remove(account).unwrap_or_default()
    }

    /// The workspace the open chat stands in.
    pub(super) fn open_workspace(&self) -> Option<&str> {
        let open = self.turn.session.as_deref()?;
        let row = self.sessions.items.iter().filter(|row| row.session_id.as_ref() == open);
        by_workspace(&self.workspaces, row).into_keys().find(|id| *id != UNGROUPED)
    }

    /// Every session of `account` in the order the sidebar uses, hidden ones
    /// included. Pinned sessions are moved to the front only when listed.
    pub(super) fn session_order(&self, account: &str) -> Vec<String> {
        let rows = self.account_rows(account);
        let ids: Vec<String> = rows.iter().map(|row| row.session_id.to_string()).collect();
        if self.sessions.view.order_by == OrderBy::Updated {
            return ids;
        }
        let summaries: HashMap<_, _> = rows
            .iter()
            .map(|row| {
                let id = row.session_id.to_string();
                let summary = Summary {
                    id: id.clone(),
                    updated_at: row.updated_at.max(0) as u64,
                    ..Summary::default()
                };
                (id, summary)
            })
            .collect();
        let state = SessionRowState {
            pinned_session_ids: self.sessions.pinned.iter().cloned().collect(),
            archived_session_ids: self.sessions.archived.iter().cloned().collect(),
            ..SessionRowState::default()
        };
        let saved = self.sessions.orders.get(account).map(|saved| {
            new_sessions_first(&ids, saved, |id| self.sessions.archived.contains(id))
        });
        reconcile_manual_order(&ids, saved.as_deref(), &summaries, Some(&state))
    }

    /// The orders to save. An unused session has no place in them, so it counts
    /// as new when it starts, whichever event tells this window first.
    fn session_orders(&self) -> SessionOrders {
        let unused: HashSet<&str> = self
            .sessions
            .items
            .iter()
            .filter(|row| row.blank)
            .map(|row| row.session_id.as_ref())
            .collect();
        self.workspaces
            .iter()
            .map(|workspace| workspace.workspace_id.as_str())
            .chain([UNGROUPED, FLAT])
            .map(|account| {
                let mut order = self.session_order(account);
                order.retain(|id| !unused.contains(id.as_str()));
                (account.to_owned(), order)
            })
            .collect()
    }

    /// Start a manual order from the order on screen, or drop the saved one.
    pub(super) fn set_order_by(&mut self, order: OrderBy) {
        if self.sessions.view.order_by == order {
            return;
        }
        self.sessions.orders = match order {
            OrderBy::Manual => self.session_orders(),
            OrderBy::Updated => SessionOrders::new(),
        };
        self.sessions.view.order_by = order;
    }

    /// Put `session` first in every manual order that lists it.
    pub(super) fn lead_session_order(&mut self, session: &str) {
        if self.sessions.view.order_by != OrderBy::Manual {
            return;
        }
        let mut orders = self.session_orders();
        for order in orders.values_mut() {
            if let Some(index) = order.iter().position(|id| id == session) {
                order[..=index].rotate_right(1);
            }
        }
        self.sessions.orders = orders;
        self.sessions.view.save(&self.sessions.orders);
    }

    /// Place `session` next to `target` within `workspace`, or within the list
    /// without groups. The sidebar is ordered manually from then on.
    pub(super) fn move_session(
        &mut self,
        workspace: Option<&str>,
        session: &str,
        target: &str,
        after: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let account = workspace.unwrap_or(FLAT);
        let mut orders = self.session_orders();
        let Some(order) = orders.get_mut(account) else {
            return;
        };
        let Some(from) = order.iter().position(|id| id == session) else {
            return;
        };
        let moved = order.remove(from);
        // The row of a session that does not exist yet leads its workspace.
        let at = order
            .iter()
            .position(|id| id == target)
            .map_or(0, |index| index + usize::from(after));
        order.insert(at, moved);
        self.sessions.orders = orders;
        self.sessions.view.order_by = OrderBy::Manual;
        self.sessions.view.save(&self.sessions.orders);
        self.publish_sessions(window, cx);
    }

    /// The workspace each one is nested in; none outside the tree view.
    pub(super) fn workspace_parents(&self) -> HashMap<&str, Option<&str>> {
        let nested = self.sessions.view.group_by == GroupBy::Tree;
        let parent = |workspace: &Workspace| {
            self.workspaces
                .iter()
                .filter(|other| {
                    other.workspace_id != workspace.workspace_id
                        && workspace
                            .path
                            .strip_prefix(other.path.as_str())
                            .is_some_and(|rest| rest.starts_with('/'))
                })
                .max_by_key(|other| other.path.len())
                .map(|other| other.workspace_id.as_str())
        };
        self.workspaces
            .iter()
            .map(|workspace| {
                let parent = nested.then(|| parent(workspace)).flatten();
                (workspace.workspace_id.as_str(), parent)
            })
            .collect()
    }

    /// Ask the Host to place `workspace` next to `target`, its sibling. The
    /// sidebar follows when the Host publishes the new order.
    pub(super) fn move_workspace(
        &self,
        workspace: &str,
        target: &str,
        after: bool,
        cx: &mut Context<Self>,
    ) {
        let before = if after {
            let parents = self.workspace_parents();
            let parent = parents.get(target);
            self.workspaces
                .iter()
                .map(|row| row.workspace_id.as_str())
                .filter(|id| parents.get(id) == parent)
                .skip_while(|id| *id != target)
                .nth(1)
        } else {
            Some(target)
        };
        if before == Some(workspace) {
            return;
        }
        let mut request = json!({ "workspaceId": workspace });
        if let Some(before) = before {
            request["beforeWorkspaceId"] = before.into();
        }
        cx.spawn(async move |_, _| {
            if let Err(error) =
                transport::call("workspace/insertBefore", json!({ "request": request })).await
            {
                log::warn!("workspace/insertBefore: {error}");
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{UNGROUPED, by_workspace, new_sessions_first};
    use serde_json::{from_value, json};

    #[test]
    fn a_chat_stands_where_it_is_listed_or_in_its_folder() {
        let workspaces: Vec<super::Workspace> = from_value(json!([
            { "workspaceId": "folder", "path": "/repo", "sessionIds": ["listed-here"] },
            { "workspaceId": "group", "path": "/agent%2Fbox", "sessionIds": ["remote", "moved"] },
        ])).unwrap();
        let chats: Vec<super::SessionSummary> = [
            ("listed-here", Some("/repo")), ("new", Some("/repo")), ("moved", Some("/repo")),
            ("remote", Some("/home/box")), ("elsewhere", Some("/tmp")), ("nowhere", None),
        ].map(|(id, cwd)| from_value(json!({ "sessionId": id, "cwd": cwd })).unwrap()).into();
        let groups = by_workspace(&workspaces, chats.iter());
        let ids = |group: &str| groups[group].iter().map(|row| row.session_id.as_ref()).collect::<Vec<_>>();
        assert_eq!(ids("folder"), ["listed-here", "new"]);
        assert_eq!(ids("group"), ["moved", "remote"]);
        assert_eq!(ids(UNGROUPED), ["elsewhere", "nowhere"]);
        assert_eq!(groups.len(), 3);
    }

    #[test]
    fn sessions_a_saved_order_lacks_lead_it_newest_first() {
        let ids = ["newest", "new", "b", "old-archive", "a"].map(str::to_owned);
        let saved = ["a", "b", "deleted"].map(str::to_owned);
        assert_eq!(
            new_sessions_first(&ids, &saved, |id| id == "old-archive"),
            ["newest", "new", "a", "b", "deleted"]
        );
    }
}
