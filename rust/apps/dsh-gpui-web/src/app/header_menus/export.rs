//! Session exports live above the selected conversation. A dismissed download
//! keeps running, but cannot reopen its dialog when its result arrives.
use super::{Hero, session_log_text};
use crate::transport;
use dsh_client_ui_primitives::units::u131a::render::{ModalProps, modal};
use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, button};
use dsh_session_query_session_log_export::units::u030b::{
    LogZipWriter, MISSING_ATTACHMENTS_FILENAME, SESSION_LOG_FILENAME, attachment_refs_in_events,
    descendant_log_path, file_entry_path, format_session_markdown, media_entry_path,
    serialize_session_log, session_log_zip_filename,
};
use gpui::{AnyElement, App, Context, Window, deferred, div, prelude::*};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Status {
    Preparing,
    Started,
    Failed,
}
impl Status {
    fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Preparing => ("dialog.preparingTitle", "dialog.preparingDescription"),
            Self::Started => ("dialog.successTitle", "dialog.successDescription"),
            Self::Failed => ("dialog.errorTitle", "dialog.commandFailed"),
        }
    }
}
struct Download {
    session: String,
    status: Status,
    open: bool,
}
#[derive(Default)]
pub(in crate::app) struct Exports {
    copying: bool,
    queue: Vec<Download>,
}
impl Exports {
    pub(super) fn busy(&self, action: &str, session: Option<&str>) -> bool {
        match action {
            "copy" => self.copying,
            "download" => self
                .queue
                .iter()
                .any(|d| Some(d.session.as_str()) == session && d.status == Status::Preparing),
            _ => false,
        }
    }
    fn start(&mut self, session: &str) -> bool {
        if self.busy("download", Some(session)) {
            return false;
        }
        self.queue.retain(|d| d.session != session);
        self.queue.push(Download {
            session: session.into(),
            open: true,
            status: Status::Preparing,
        });
        true
    }
    fn update(&mut self, session: &str, result: Option<bool>) {
        if let Some(entry) = self.queue.iter_mut().find(|d| d.session == session) {
            match result {
                None => entry.open = false,
                Some(true) => entry.status = Status::Started,
                Some(false) => entry.status = Status::Failed,
            }
        }
        self.queue
            .retain(|d| d.open || d.status == Status::Preparing);
    }
    fn current(&self) -> Option<&Download> {
        self.queue.iter().find(|d| d.open)
    }
}

fn copy_notice(outcome: Option<bool>) -> &'static str {
    match outcome {
        None => "toast.preparationFailed",
        Some(false) => "toast.clipboardFailed",
        Some(true) => "toast.copied",
    }
}

impl Hero {
    pub(super) fn copy_markdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        if self.exports.copying {
            return;
        }
        self.exports.copying = true;
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let outcome = match Host.log(&session).await {
                Ok(log) => {
                    if owner.upgrade().is_none() {
                        return;
                    }
                    let markdown = format_session_markdown(&log.events, None);
                    Some(crate::app::session_menu::copy_text(&markdown).await)
                }
                Err(_) => None,
            };
            let _ = owner.update_in(cx, |hero, window, cx| {
                hero.exports.copying = false;
                let message = session_log_text(cx, copy_notice(outcome));
                if outcome == Some(true) {
                    hero.show_success_toast(message, window, cx);
                } else {
                    hero.show_warning_toast(message, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn download_session_log(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(session) = self.turn.session.clone() {
            self.download_session_log_for(&session, window, cx);
        }
    }
    pub(in crate::app) fn download_session_log_for(
        &mut self,
        session: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.exports.start(session) {
            return;
        }
        let session = session.to_owned();
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = archive(&Host, &session).await;
            if owner.upgrade().is_none() {
                return;
            }
            let saved = result.and_then(|bytes| {
                let blob = crate::platform::blob_from_bytes(&bytes, "application/zip").ok_or(())?;
                crate::platform::save_blob(&session_log_zip_filename(&session), &blob)
                    .map_err(|_| ())
            });
            let _ = owner.update_in(cx, |hero, _, cx| {
                hero.exports.update(&session, Some(saved.is_ok()));
                cx.notify();
            });
        })
        .detach();
    }
    pub(in crate::app) fn export_dialog(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let entry = self.exports.current()?;
        let session = entry.session.clone();
        let (title, description) = entry.status.labels();
        let who = session_log_text(cx, "dialog.session").replace("{sessionId}", &session);
        let owner = cx.weak_entity();
        let close: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
            let _ = owner.update(cx, |hero, cx| {
                hero.exports.update(&session, None);
                cx.notify();
            });
        });
        let label = session_log_text(cx, "dialog.close");
        let footer = button(
            "export-close",
            label.clone(),
            ButtonVariant::Primary,
            ButtonSize::Md,
            None,
            false,
            Some(close.clone()),
            cx,
        );
        let view = modal(
            &ModalProps {
                title: session_log_text(cx, title).to_string(),
                description: Some(format!("{who} {}", session_log_text(cx, description))),
                close_label: Some(label.to_string()),
                ..Default::default()
            },
            None,
            Some(footer.into_any_element()),
            close,
            cx,
        );
        let size = window.viewport_size();
        Some(
            deferred(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(size.width)
                    .h(size.height)
                    .child(view),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }
}

#[derive(Deserialize)]
struct Log {
    header: Value,
    events: Vec<Value>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    session_id: String,
    parent_session_id: Option<String>,
    origin: Option<String>,
}
#[derive(Deserialize)]
struct List {
    items: Vec<Row>,
}
#[derive(Deserialize)]
struct Bytes {
    data: String,
}
trait Source {
    async fn log(&self, session: &str) -> Result<Log, ()>;
    async fn list(&self) -> Result<List, ()>;
    async fn attachment(
        &self,
        session: &str,
        kind: &str,
        reference: &Value,
    ) -> Result<Option<Vec<u8>>, ()>;
}
struct Host;
// A single export response can contain a whole log or a base64 file (71 MiB raw cap on Host).
const LIMIT: u32 = 96 * 1024 * 1024;
impl Source for Host {
    async fn log(&self, session: &str) -> Result<Log, ()> {
        transport::unary_result_within("session/exportLog", json!({"sessionId":session}), LIMIT)
            .await
            .map_err(|_| ())?
            .ok_or(())
    }
    async fn list(&self) -> Result<List, ()> {
        transport::unary_result_within("session/list", json!({}), LIMIT)
            .await
            .map_err(|_| ())?
            .ok_or(())
    }
    async fn attachment(
        &self,
        session: &str,
        kind: &str,
        reference: &Value,
    ) -> Result<Option<Vec<u8>>, ()> {
        let args = json!({"request":{"sessionId":session,"kind":kind,"attachment":reference}});
        transport::unary_result_within::<Bytes>("session/exportAttachment", args, LIMIT)
            .await
            .map_err(|_| ())?
            .map(|value| crate::platform::base64_decode(&value.data).ok_or(()))
            .transpose()
    }
}

/// Lineage preorder. Forks and side conversations do not contribute a subtree.
fn descendants(root: &str, list: List) -> Vec<(String, String)> {
    let mut children = HashMap::<String, Vec<String>>::new();
    for row in list.items {
        if row.origin.as_deref() == Some("subagent")
            && let Some(parent) = row.parent_session_id
        {
            children.entry(parent).or_default().push(row.session_id);
        }
    }
    let mut result = Vec::new();
    let mut seen = HashSet::from([root.to_owned()]);
    let mut pending: Vec<_> = children
        .remove(root)
        .unwrap_or_default()
        .into_iter()
        .map(|id| (id, root.to_owned()))
        .collect();
    pending.reverse();
    while let Some((id, parent)) = pending.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        if let Some(nested) = children.remove(&id) {
            pending.extend(nested.into_iter().rev().map(|child| (child, id.clone())));
        }
        result.push((id, parent));
    }
    result
}

async fn archive(source: &impl Source, root: &str) -> Result<Vec<u8>, ()> {
    let mut zip = LogZipWriter::default();
    let mut media = Vec::new();
    let mut files = Vec::new();
    let mut paths = HashSet::new();
    let mut missing = String::new();
    let ids = descendants(root, source.list().await?);
    let mut included = HashSet::new();
    let children = ids
        .iter()
        .map(|(id, parent)| (id.as_str(), Some(parent.as_str())));
    for (session, parent) in std::iter::once((root, None)).chain(children) {
        // Never follow a stale edge: skip an entire detached subtree before
        // collecting any of its attachment references or reading its children.
        if parent.is_some_and(|id| !included.contains(id)) {
            continue;
        }
        let log = source.log(session).await?;
        if log.header["id"].as_str() != Some(session) {
            return Err(());
        }
        if parent.is_some()
            && (log.header["origin"] != "subagent"
                || log.header["parentSession"].as_str() != parent)
        {
            continue;
        }
        included.insert(session);
        let content = serialize_session_log(&log.header, &log.events);
        let (images, documents) = attachment_refs_in_events(&log.events);
        drop(log);
        let path = if session == root {
            SESSION_LOG_FILENAME.to_string()
        } else {
            descendant_log_path(session)
        };
        if !paths.insert(path.clone()) {
            return Err(());
        }
        zip.push(&path, content.as_bytes()).map_err(|_| ())?;
        drop(content);
        for (kind, refs, queue) in [
            ("image", images, &mut media),
            ("file", documents, &mut files),
        ] {
            for reference in refs {
                // An opaque, malformed reference must never become a ZIP path.
                let valid = reference["attachmentId"]
                    .as_str()
                    .and_then(|id| id.strip_prefix("sha256:"))
                    .is_some_and(|digest| {
                        digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
                    });
                if !valid {
                    missing.push_str("invalid attachment reference\n");
                    continue;
                }
                let path = if kind == "image" {
                    media_entry_path(&reference)
                } else {
                    file_entry_path(&reference)
                };
                if paths.insert(path.clone()) {
                    queue.push((session, kind, path, reference));
                }
            }
        }
    }
    for (session, kind, path, reference) in media.into_iter().chain(files) {
        match source.attachment(session, kind, &reference).await? {
            Some(data) => zip.push(&path, &data).map_err(|_| ())?,
            None => missing.push_str(&format!("{path}\tattachment not found or invalid\n")),
        }
    }
    if !missing.is_empty() {
        zip.push(MISSING_ATTACHMENTS_FILENAME, missing.as_bytes())
            .map_err(|_| ())?;
    }
    Ok(zip.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::FutureExt;
    use std::cell::RefCell;

    #[test]
    fn exports_are_fifo_while_active_downloads_and_copy_are_deduplicated() {
        let mut state = Exports::default();
        assert!(state.start("a"));
        assert!(state.start("b"));
        state.update("b", Some(true));
        assert_eq!(state.current().unwrap().session, "a");
        state.update("a", None);
        assert!(!state.start("a"));
        assert_eq!(state.current().unwrap().status, Status::Started);
        state.update("a", Some(false));
        state.update("b", None);
        assert!(state.current().is_none());
        assert!(state.start("a"));
        state.update("a", Some(false));
        assert_eq!(state.current().unwrap().status, Status::Failed);
        state.copying = true;
        assert!(state.busy("copy", Some("b")));
        assert!(!state.busy("download", Some("a")));
        assert_eq!(copy_notice(None), "toast.preparationFailed");
        assert_eq!(copy_notice(Some(false)), "toast.clipboardFailed");
        assert_eq!(copy_notice(Some(true)), "toast.copied");
    }
    #[test]
    fn export_dictionaries_cover_all_states() {
        use super::super::{Locale, SESSION_LOG_COPY};
        for locale in [
            Locale::Zh,
            Locale::En,
            Locale::Es,
            Locale::Ja,
            Locale::Fr,
            Locale::De,
            Locale::Ru,
            Locale::Pt,
        ] {
            let dictionary: HashSet<_> = SESSION_LOG_COPY
                .iter()
                .filter(|(l, _, text)| *l == locale && !text.is_empty())
                .map(|(_, name, _)| *name)
                .collect();
            assert_eq!(dictionary.len(), 14);
            for status in [Status::Started, Status::Preparing, Status::Failed] {
                let (title, desc) = status.labels();
                assert!(dictionary.contains(title) && dictionary.contains(desc));
            }
        }
    }
    #[derive(Default)]
    struct Fixture {
        reads: RefCell<Vec<String>>,
        fail: bool,
        reparented: bool,
    }
    impl Source for Fixture {
        async fn list(&self) -> Result<List, ()> {
            Ok(serde_json::from_value(json!({"items":[
                {"sessionId":"fork","parentSessionId":"root"},
                {"sessionId":"child","parentSessionId":"root","origin":"subagent"},
                {"sessionId":"sibling","parentSessionId":"root","origin":"subagent"},
                {"sessionId":"nested","parentSessionId":"child","origin":"subagent"},
                {"sessionId":"root","parentSessionId":"nested","origin":"subagent"},
                {"sessionId":"ignored","parentSessionId":"fork","origin":"subagent"}
            ]}))
            .unwrap())
        }
        async fn log(&self, session: &str) -> Result<Log, ()> {
            self.reads.borrow_mut().push(session.into());
            let mut blocks = vec![
                json!({"type":"image","attachment":{"attachmentId":format!("sha256:{}","a".repeat(64)),"mediaType":"image/png"}}),
            ];
            if session == "nested" {
                for name in ["a/b.txt", "missing.txt"] {
                    blocks.push(json!({"type":"file","attachment":{"attachmentId":format!("sha256:{}","b".repeat(64)),"name":name}}));
                }
            }
            let parent = match session {
                "child" if self.reparented => "unrelated",
                "nested" => "child",
                _ => "root",
            };
            Ok(Log {
                header: json!({"id":session,"origin":"subagent","parentSession":parent}),
                events: vec![json!({"type":"user/message","data":{"content":blocks}})],
            })
        }
        async fn attachment(
            &self,
            session: &str,
            kind: &str,
            reference: &Value,
        ) -> Result<Option<Vec<u8>>, ()> {
            self.reads.borrow_mut().push(format!("{session}:{kind}"));
            if self.fail {
                return Err(());
            }
            Ok((reference["name"] != "missing.txt").then(|| b"fixture payload".to_vec()))
        }
    }
    #[test]
    fn reparented_subtree_is_not_exported_or_followed() {
        let source = Fixture {
            reparented: true,
            ..Default::default()
        };
        let bytes = archive(&source, "root").now_or_never().unwrap().unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("subagents/sibling/"));
        assert!(!text.contains("subagents/child/"));
        assert!(!text.contains("subagents/nested/"));
        assert_eq!(
            *source.reads.borrow(),
            ["root", "child", "sibling", "root:image"]
        );
    }

    #[test]
    fn archives_only_delegated_subtrees_and_reports_missing_objects() {
        let source = Fixture::default();
        let bytes = archive(&source, "root").now_or_never().unwrap().unwrap();
        assert_eq!(
            *source.reads.borrow(),
            [
                "root",
                "child",
                "nested",
                "sibling",
                "root:image",
                "nested:file",
                "nested:file"
            ]
        );
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("subagents/nested/session.v2.jsonl"));
        assert!(text.contains("/a_b.txt"));
        assert!(text.contains("attachments-missing.txt"));
        assert!(text.contains("missing.txt\t"));
        assert_eq!(text.matches("fixture payload").count(), 2);
        assert!(
            archive(
                &Fixture {
                    fail: true,
                    ..Default::default()
                },
                "root"
            )
            .now_or_never()
            .unwrap()
            .is_err()
        );
    }
}
