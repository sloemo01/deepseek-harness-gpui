//! What the connectors and servers put into the left column of "My plugins",
//! and the page, dialog and refusal that come with them there.

use dsh_client_ui_plugin_manager::units::u151a::mine_model::SectionRow;
use dsh_client_ui_plugin_manager::units::u153b::state::Snapshot;
use gpui::{AnyElement, Context, EventEmitter, Window};

use super::controller::{Controller, Failure, Status};
use super::{CONNECTOR_PAGE, CONNECTORS, COPY, ICONS, State, fmt, state_of, t};

/// An import is done: the page of the first server it added.
pub(in crate::app) struct Arrived(pub(in crate::app) String);
impl EventEmitter<Arrived> for Controller {}

/// The controller's parts of one frame of "My plugins".
pub(in crate::app) struct Column {
    /// A server's page, or the form for a new one.
    pub(in crate::app) page: Option<AnyElement>,
    pub(in crate::app) modal: Option<AnyElement>,
    /// A refused change or a list that did not load, while no server's page shows it.
    pub(in crate::app) notice: Option<AnyElement>,
}

impl Controller {
    /// The user's servers, newest first, then the official connectors.
    pub(in crate::app) fn section_rows(
        &self,
        snapshot: &Snapshot,
        language: &str,
    ) -> Vec<SectionRow> {
        let servers = self.servers.iter().rev().map(|server| {
            let on = server.state != "off";
            SectionRow {
                key: format!("server:{}", server.id),
                label: server.name.clone(),
                names: Vec::new(),
                package: None,
                picture: None,
                on,
                failed: server.state == "failed",
                switch: Some((on, server.raw.is_some())),
            }
        });
        let official = CONNECTORS.iter().enumerate().map(|(index, connector)| {
            let state = state_of(snapshot, connector.package);
            let title = format!("{}.title", connector.id);
            SectionRow {
                key: format!("{CONNECTOR_PAGE}{}", connector.id),
                label: t(language, &title),
                names: COPY
                    .iter()
                    .filter(|(_, key, _)| *key == title)
                    .map(|(_, _, text)| (*text).to_owned())
                    .collect(),
                package: matches!(state, Some(State::Installed | State::Enabled))
                    .then(|| connector.package.to_owned()),
                picture: Some(ICONS[index].clone()),
                on: state == Some(State::Enabled),
                failed: false,
                switch: None,
            }
        });
        servers.chain(official).collect()
    }

    /// The section's title, and the "+" menu's entries where servers can be kept.
    pub(in crate::app) fn section_texts(
        &self,
        language: &str,
    ) -> (String, Option<(String, String)>) {
        let actions = (self.status != Status::Unavailable)
            .then(|| (t(language, "custom.add"), t(language, "import.action")));
        (t(language, "title"), actions)
    }

    /// `page` is the right column's page, if it is one of the section's.
    pub(in crate::app) fn column(
        &mut self,
        page: Option<&str>,
        language: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Column {
        if self.language != language {
            self.language = language.into();
        }
        self.select_page(page);
        let mut column = Column {
            page: None,
            modal: None,
            notice: None,
        };
        if self.status == Status::Unavailable {
            return column;
        }
        let id = page.and_then(|page| page.strip_prefix("server:"));
        if page == Some("new") {
            column.modal = self.add_modal(window, cx);
            return column;
        }
        if id.is_some() {
            column.page = Some(self.detail_view(id, window, cx));
        } else if self.failure.is_some() || self.status == Status::Error {
            column.notice = Some(self.notices(cx));
        }
        column.modal = self
            .detail_modal(window, cx)
            .or_else(|| self.enable_modal(window, cx))
            .or_else(|| self.import_modal(window, cx));
        column
    }

    /// The refusal on screen: its number and its text.
    pub(in crate::app) fn refusal(&self) -> Option<(u64, String)> {
        let text = match self.failure.as_ref()? {
            Failure::Conflict => t(&self.language, "custom.conflict"),
            Failure::Refused(message) => {
                fmt(&self.language, "custom.refused", &[("message", message)])
            }
        };
        Some((self.failure_seq, text))
    }

    pub(in crate::app) fn drop_refusal(&mut self, seq: u64, cx: &mut Context<Self>) {
        if self.failure_seq == seq && self.failure.take().is_some() {
            cx.notify();
        }
    }

    pub(in crate::app) fn open_import(&mut self, cx: &mut Context<Self>) {
        self.import_action(super::import::Action::Open, cx);
    }

    /// The switch in the row of the server whose page key is `key`.
    pub(in crate::app) fn switch_row(&mut self, key: &str, next: bool, cx: &mut Context<Self>) {
        if let Some(id) = key.strip_prefix("server:") {
            self.switch_server(id, next, cx);
        }
    }

    /// The list is read again first, so the new page does not call its server gone.
    pub(super) fn arrive(&mut self, page: String, cx: &mut Context<Self>) {
        self.follow(cx);
        cx.emit(Arrived(page));
    }
}

#[cfg(test)]
mod tests {
    use super::super::controller::Server;
    use super::*;
    use serde_json::json;

    fn server(name: &str, state: &str, raw: bool) -> Server {
        Server {
            id: format!("mcp-server-{name}"),
            name: name.into(),
            state: state.into(),
            error: String::new(),
            raw: raw.then(|| json!({"serverName":name,"transport":"stdio","command":"example"})),
            inherited: false,
        }
    }

    #[test]
    fn servers_come_newest_first_before_the_connectors() {
        let mut c = Controller::empty("en");
        c.servers = vec![server("old", "failed", true), server("new", "off", false)];
        let mut snapshot = Snapshot::default();
        snapshot.status = dsh_client_ui_plugin_manager::units::u153b::state::Status::Ready;
        let rows = c.section_rows(&snapshot, "de");
        assert_eq!(rows.len(), 9);
        assert_eq!(rows[0].key, "server:mcp-server-new");
        assert_eq!(
            rows[0].switch,
            Some((false, false)),
            "an entry the form cannot read is locked"
        );
        assert_eq!(
            (rows[1].on, rows[1].failed, rows[1].switch),
            (true, true, Some((true, true)))
        );
        assert_eq!(rows[2].key, "connector:feishu");
        assert!(
            rows[2].package.is_none() && !rows[2].names.is_empty() && rows[2].picture.is_some()
        );
    }

    #[test]
    fn a_page_key_names_its_server_whatever_the_name_holds() {
        for name in ["a.b", "a:b", "a b", "a#b", "server:x", "服务"] {
            let mut c = Controller::empty("en");
            let mut row = server(name, "on", true);
            row.raw = Some(json!({"serverName":name,"url":"https://example.invalid/","oauth":{}}));
            c.servers = vec![row];
            let key = c.section_rows(&Snapshot::default(), "en")[0].key.clone();
            assert_eq!(key, format!("server:mcp-server-{name}"));
            assert!(c.account_target(&key).is_some(), "{name}");
        }
    }
}
