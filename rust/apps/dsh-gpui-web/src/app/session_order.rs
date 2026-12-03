//! The order of sidebar sessions and workspaces.
//!
//! Session order belongs to this browser and is saved with the view options,
//! per workspace and for the list without groups. The Host keeps the order of
//! the workspaces.

use std::collections::HashMap;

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

impl Hero {
    fn account_rows(&self, account: &str) -> Vec<&SessionSummary> {
        let path = self
            .workspaces
            .iter()
            .find(|workspace| workspace.workspace_id == account)
            .map(|workspace| workspace.path.as_str());
        self.sessions
            .items
            .iter()
            .filter(|row| match account {
                FLAT => true,
                UNGROUPED => !self
                    .workspaces
                    .iter()
                    .any(|workspace| row.cwd.as_deref() == Some(workspace.path.as_str())),
                _ => path.is_some() && row.cwd.as_deref() == path,
            })
            .collect()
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
        reconcile_manual_order(
            &ids,
            self.sessions.orders.get(account).map(Vec::as_slice),
            &summaries,
            Some(&state),
        )
    }

    fn session_orders(&self) -> SessionOrders {
        self.workspaces
            .iter()
            .map(|workspace| workspace.workspace_id.as_str())
            .chain([UNGROUPED, FLAT])
            .map(|account| (account.to_owned(), self.session_order(account)))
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
