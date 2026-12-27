//! Platform-neutral state machine backing the manage-shares dialog.
use super::owner_shares::{OwnerShares, RemoteResult};
use crate::units::u049d::{OwnerShareView, StopShareRequest};
use std::sync::Arc;
use std::collections::HashMap;
use crate::units::u049d::{OwnerShareList, ReconnectShareRequest};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReconnectState { Busy, Missing, Expired, Held, Failed }
impl ReconnectState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Busy => "manage.reconnecting",
            Self::Missing => "viewer.reason.share-not-found",
            Self::Expired => "viewer.reason.share-expired",
            Self::Held => "dialog.ownerStateHeld",
            Self::Failed => "manage.reconnectFailed",
        }
    }
}

pub fn reconnect_visible(online: bool, expires: Option<&str>, state: Option<ReconnectState>, now: i64) -> bool {
    !online && !matches!(state, Some(ReconnectState::Missing | ReconnectState::Expired))
        && expires.is_none_or(|deadline| chrono::DateTime::parse_from_rfc3339(deadline)
            .is_ok_and(|date| now < date.timestamp_millis()))
}

fn reconnect_error(result: Result<RemoteResult<()>, String>) -> Option<ReconnectState> {
    match result {
        Ok(RemoteResult::Ok(())) => None,
        Ok(RemoteResult::Err { code, .. }) => Some(match code.as_str() {
            "liveshareShares/share-not-found" => ReconnectState::Missing,
            "liveshareShares/share-expired" => ReconnectState::Expired,
            "liveshareShares/owner-state-held" => ReconnectState::Held,
            _ => ReconnectState::Failed,
        }),
        Err(_) => Some(ReconnectState::Failed),
    }
}

pub struct ReconnectOutcome {
    pub error: Option<ReconnectState>,
    pub refreshed: Result<RemoteResult<OwnerShareList>, String>,
}

pub async fn reconnect_row(shares: &dyn OwnerShares, id: &str) -> ReconnectOutcome {
    let error = reconnect_error(shares.reconnect(ReconnectShareRequest { share_id: id.into() }).await);
    // Even a failed handshake can restart automatic retries. Never replace other rows.
    ReconnectOutcome { error, refreshed: shares.list().await }
}

impl ReconnectOutcome {
    pub fn apply(self, id: &str, rows: &mut Vec<OwnerShareView>, states: &mut HashMap<String, ReconnectState>) -> bool {
        states.remove(id);
        if let Some(error) = self.error { states.insert(id.into(), error); }
        let Ok(RemoteResult::Ok(list)) = self.refreshed else { return false };
        if let Some(index) = rows.iter().position(|row| row.share_id == id) {
            if let Some(row) = list.shares.into_iter().find(|row| row.share_id == id) {
                if row.online { states.remove(id); }
                rows[index] = row;
            } else {
                states.remove(id);
                rows.remove(index);
            }
        }
        true
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManageSharesError {
    Transport(String),
    Host(String),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManageSharesState {
    Loading,
    Empty,
    Error(ManageSharesError),
    Ready,
}
#[derive(Clone, Debug, Default)]
pub struct ManageSharesModel {
    pub shares: Vec<OwnerShareView>,
    pub state: Option<ManageSharesState>,
    pub primary_session: std::collections::HashMap<String, String>,
    pub stopping: Option<String>,
    pub reconnects: HashMap<String, ReconnectState>,
    pub confirm_stop: Option<String>,
}
impl ManageSharesModel {
    pub fn share_or_default(&self, share_id: &str) -> Option<String> {
        self.primary_session.get(share_id).cloned().or_else(|| {
            self.shares
                .iter()
                .find(|s| s.share_id == share_id)
                .and_then(|s| s.session_ids.first().cloned())
        })
    }
    pub async fn load(&mut self, shares: &dyn OwnerShares) {
        self.state = Some(ManageSharesState::Loading);
        match shares.list().await {
            Err(error) => {
                self.state = Some(ManageSharesState::Error(ManageSharesError::Transport(
                    error,
                )))
            }
            Ok(RemoteResult::Err { code, .. }) => {
                self.state = Some(ManageSharesState::Error(ManageSharesError::Host(code)))
            }
            Ok(RemoteResult::Ok(list)) => {
                self.shares = list.shares;
                self.state = Some(if self.shares.is_empty() {
                    ManageSharesState::Empty
                } else {
                    ManageSharesState::Ready
                });
            }
        }
    }
    pub async fn stop(&mut self, shares: Arc<dyn OwnerShares>, share_id: &str) {
        self.stopping = Some(share_id.to_owned());
        let result = shares
            .stop(StopShareRequest {
                share_id: share_id.to_owned(),
            })
            .await;
        self.stopping = None;
        self.confirm_stop = None;
        match result {
            Err(error) => {
                self.state = Some(ManageSharesState::Error(ManageSharesError::Transport(
                    error,
                )))
            }
            Ok(RemoteResult::Err { code, .. }) => {
                self.state = Some(ManageSharesState::Error(ManageSharesError::Host(code)))
            }
            Ok(RemoteResult::Ok(_)) => self.load(&*shares).await,
        }
    }
    pub fn select_primary(&mut self, share_id: &str, session_id: &str) {
        self.primary_session
            .insert(share_id.to_owned(), session_id.to_owned());
    }
    pub fn request_stop(&mut self, share_id: &str) {
        self.confirm_stop = Some(share_id.to_owned());
    }
    pub fn cancel_stop(&mut self) {
        self.confirm_stop = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refresh_only_touches_the_attempted_row_even_on_failure() {
        fn row(id: &str, online: bool) -> OwnerShareView {
            serde_json::from_value(serde_json::json!({
                "shareId":id, "sessionId":"s", "sessionIds":["s"], "sessionTitle":"title",
                "link":"", "createdAt":"", "allowsFork":false, "sessionMode":"view", "online":online
            })).unwrap()
        }
        let mut rows = vec![row("a", false), row("b", true)];
        let mut states = HashMap::from([("a".into(), ReconnectState::Busy)]);
        let outcome = ReconnectOutcome {
            error: Some(ReconnectState::Failed),
            refreshed: Ok(RemoteResult::Ok(OwnerShareList { shares: vec![row("a", true), row("b", false)] })),
        };
        assert!(outcome.apply("a", &mut rows, &mut states));
        assert!(rows[0].online && rows[1].online && states.is_empty());
        let missing = ReconnectOutcome {
            error: Some(ReconnectState::Missing),
            refreshed: Ok(RemoteResult::Ok(OwnerShareList::default())),
        };
        assert!(missing.apply("a", &mut rows, &mut states));
        assert_eq!(rows, vec![row("b", true)]);
    }

    #[test]
    fn reconnect_only_offline_before_expiry_and_without_a_terminal_refusal() {
        let end = Some("1970-01-01T00:00:01Z");
        assert!(reconnect_visible(false, end, None, 999));
        assert!(!reconnect_visible(false, end, None, 1000));
        assert!(!reconnect_visible(true, None, None, 0));
        assert!(!reconnect_visible(false, Some("bad"), None, 0));
        for (code, state, retry) in [("share-not-found", ReconnectState::Missing, false), ("share-expired", ReconnectState::Expired, false), ("owner-state-held", ReconnectState::Held, true), ("relay-unavailable", ReconnectState::Failed, true)] {
            let result = reconnect_error(Ok(RemoteResult::Err { code: format!("liveshareShares/{code}"), message: String::new(), details: serde_json::Value::Null }));
            assert_eq!(result, Some(state));
            assert_eq!(reconnect_visible(false, None, result, 0), retry);
        }
    }
}
