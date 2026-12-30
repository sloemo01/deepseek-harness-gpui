//! `@path` mentions in user messages (oracle `fileReferenceRule` and
//! `folderReferenceRule`) and the Host-confirmed presence that turns one into
//! a chip. A mention whose path is not confirmed keeps its original spelling.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::rc::{Rc, Weak};
use std::time::Duration;

use dsh_client_ui_core::conversation::browser::{SessionFollowFrame, SessionWireEvent};
use futures::future::join_all;
use gpui::{App, BackgroundExecutor, Context, EntityId, Global, WeakEntity};
use serde_json::{Value, json};

use super::Hero;
use crate::transport::{self, UnaryFailure};

/// One `@path` or `@"quoted path"` token.
pub(super) struct Mention {
    /// Byte range of the token in the message text.
    pub(super) range: Range<usize>,
    pub(super) path: String,
    /// The path's last segment.
    pub(super) label: String,
    /// The path ends with `/`.
    pub(super) folder: bool,
}

/// Mentions of `text` in order: tokens that start the text or follow
/// whitespace, without trailing sentence punctuation unless quoted.
pub(super) fn mentions(text: &str) -> Vec<Mention> {
    let mut found = Vec::new();
    let mut previous: Option<char> = None;
    let mut chars = text.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        let starts = c == '@' && previous.is_none_or(char::is_whitespace);
        previous = Some(c);
        if !starts {
            continue;
        }
        let rest = &text[start + 1..];
        let quoted = rest
            .strip_prefix('"')
            .and_then(|body| body.find(['"', '\n']).filter(|end| *end > 0 && body[*end..].starts_with('"')));
        let raw_len = match quoted {
            Some(end) => end + 3,
            None => {
                let token = rest.find(char::is_whitespace).map_or(rest, |end| &rest[..end]);
                let trimmed = token.trim_end_matches(['.', ',', ';', ':', '!', '?', '，', '。', '；', '：', '！', '？']);
                trimmed.len() + 1
            }
        };
        if raw_len <= 1 {
            continue;
        }
        let raw = &text[start..start + raw_len];
        let path = raw[1..].trim_start_matches('"').trim_end_matches('"').to_owned();
        let label = path
            .split(['/', '\\'])
            .filter(|part| !part.is_empty())
            .next_back()
            .unwrap_or(&raw[1..])
            .to_owned();
        found.push(Mention {
            range: start..start + raw_len,
            folder: path.ends_with('/'),
            path,
            label,
        });
        // Skip the token so an `@` inside it starts nothing.
        while chars.peek().is_some_and(|(ix, _)| *ix < start + raw_len) {
            previous = chars.next().map(|(_, c)| c);
        }
    }
    found
}

const BATCH: usize = 8;
/// Chats whose answers stay after they are left, so that their links show at
/// once when they are opened again. Opening one asks anew.
const KEPT_CHATS: usize = 8;
const STAT_TIMEOUT: Duration = Duration::from_secs(10);

/// A follow snapshot can carry a turn end missed while disconnected. On a
/// first open there is no cursor to extend; the reopen hook refreshes it.
pub(super) fn snapshot_turn_end(records: &Value, after: Option<i64>) -> Option<i64> {
    let after = after?;
    records.as_array()?.iter().rev().find_map(|record| {
        let event = record.get("event").unwrap_or(record);
        let seq = event["seq"].as_i64()?;
        (seq > after && event["type"] == "turn/end").then_some(seq)
    })
}

#[derive(Default)]
struct Known {
    present: Option<bool>,
    asked: u64,
    queued: bool,
}

struct Ask {
    session: String,
    path: String,
    id: u64,
}

#[derive(Default)]
struct Session {
    known: HashMap<String, Known>,
    views: HashMap<EntityId, WeakEntity<Hero>>,
    revision: u64,
    last_end: Option<i64>,
}

#[derive(Default)]
struct Presence {
    sessions: HashMap<String, Session>,
    queued: VecDeque<Ask>,
    asks: u64,
    pumping: bool,
    /// Chats that no view shows any more, the one left last at the end.
    left: VecDeque<String>,
}

impl Presence {
    fn present(&mut self, session: &str, path: &str) -> bool {
        let Some(open) = self.sessions.get_mut(session) else { return false };
        if let Some(known) = open.known.get(path) {
            return known.present == Some(true);
        }
        let mut known = Known::default();
        Self::queue(&mut self.queued, &mut self.asks, session, path, &mut known);
        open.known.insert(path.to_owned(), known);
        false
    }

    fn committed_event(&mut self, session: &str, event: &SessionWireEvent) -> bool {
        event.event_type == "turn/end" && self.committed_end(session, event.seq)
    }

    fn committed_end(&mut self, session: &str, seq: i64) -> bool {
        let Some(open) = self.sessions.get_mut(session) else { return false };
        if open.last_end.is_some_and(|last| last >= seq) {
            return false;
        }
        open.last_end = Some(seq);
        self.refresh(session);
        true
    }

    /// Leave old answers in place until the Host replies. An unsent ask
    /// already checks the current file, so it doesn't need to be queued again.
    fn refresh(&mut self, session: &str) {
        if let Some(open) = self.sessions.get_mut(session) {
            for (path, known) in &mut open.known {
                if !known.queued {
                    Self::queue(&mut self.queued, &mut self.asks, session, path, known);
                }
            }
        }
    }

    fn queue(queue: &mut VecDeque<Ask>, asks: &mut u64, session: &str, path: &str, known: &mut Known) {
        *asks += 1;
        known.asked = *asks;
        known.queued = true;
        queue.push_back(Ask { session: session.to_owned(), path: path.to_owned(), id: *asks });
    }

    fn take_batch(&mut self) -> Vec<Ask> {
        let sessions = &mut self.sessions;
        let count = self.queued.len().min(BATCH);
        self.queued
            .drain(..count)
            .inspect(|ask| {
                if let Some(known) = sessions.get_mut(&ask.session).and_then(|s| s.known.get_mut(&ask.path)) {
                    known.queued = false;
                }
            })
            .collect()
    }

    fn answer(&mut self, ask: &Ask, present: Option<bool>) -> bool {
        let Some(known) = self.sessions.get_mut(&ask.session).and_then(|s| s.known.get_mut(&ask.path))
            .filter(|known| known.asked == ask.id) else { return false };
        // A transport or permission error does not say whether the file exists.
        let Some(present) = present else { return false };
        known.present.replace(present).unwrap_or(false) != present
    }

    fn shown(&mut self, session: &str) {
        self.left.retain(|left| left != session);
    }

    fn hidden(&mut self, session: String) {
        self.shown(&session);
        self.left.push_back(session);
        while self.left.len() > KEPT_CHATS {
            if let Some(oldest) = self.left.pop_front() {
                self.forget(&oldest);
            }
        }
    }

    fn forget(&mut self, session: &str) {
        self.sessions.remove(session);
        self.queued.retain(|ask| ask.session != session);
    }
}

/// The application shares a file answer between all views of the same chat.
#[derive(Default)]
struct Cache(Rc<RefCell<Presence>>);
impl Global for Cache {}

#[derive(Default)]
pub(super) struct View {
    binding: Option<(String, EntityId, Weak<RefCell<Presence>>)>,
}

impl View {
    fn follow(&mut self, session: Option<&str>, cx: &mut Context<Hero>) {
        if self.binding.as_ref().map(|(id, _, _)| id.as_str()) == session {
            return;
        }
        self.leave();
        if let Some(session) = session {
            let view = cx.weak_entity();
            let id = view.entity_id();
            let cache = &cx.default_global::<Cache>().0;
            {
                let mut cache = cache.borrow_mut();
                cache.shown(session);
                cache.sessions.entry(session.to_owned()).or_default().views.insert(id, view);
            }
            self.binding = Some((session.to_owned(), id, Rc::downgrade(cache)));
        }
    }

    fn leave(&mut self) {
        if let Some((session, id, cache)) = self.binding.take()
            && let Some(cache) = cache.upgrade()
        {
            let mut cache = cache.borrow_mut();
            if let Some(open) = cache.sessions.get_mut(&session) {
                open.views.remove(&id);
                if open.views.is_empty() {
                    cache.hidden(session);
                }
            }
        }
    }

    /// Part of the kept row stamp; it changes only if a link changes.
    pub(super) fn revision(&self, session: Option<&str>) -> u64 {
        let Some((bound, _, cache)) = &self.binding else { return 0 };
        let Some(cache) = cache.upgrade().filter(|_| session == Some(bound.as_str())) else { return 0 };
        cache.borrow().sessions.get(bound).map_or(0, |open| open.revision)
    }
}

impl Drop for View {
    fn drop(&mut self) {
        self.leave();
    }
}

/// An unknown path of an open chat is queued and reads as absent until confirmed.
pub(super) fn present(session: &str, path: &str, cx: &App) -> bool {
    let Some(cache) = cx.try_global::<Cache>() else { return false };
    let present = cache.0.borrow_mut().present(session, path);
    cache.pump(cx);
    present
}

impl Cache {
    /// One pump per app, at most `BATCH` stats in progress. Each batch repaints
    /// only the views whose displayed answers changed.
    fn pump(&self, cx: &App) {
        {
            let mut cache = self.0.borrow_mut();
            if cache.pumping || cache.queued.is_empty() {
                return;
            }
            cache.pumping = true;
        }
        let weak = Rc::downgrade(&self.0);
        cx.spawn(async move |cx| {
            let executor = cx.background_executor().clone();
            loop {
                let Some(cache) = weak.upgrade() else { return };
                let batch = {
                    let mut cache = cache.borrow_mut();
                    if cache.queued.is_empty() {
                        cache.pumping = false;
                        return;
                    }
                    cache.take_batch()
                };
                drop(cache);
                let answers = join_all(batch.iter().map(|ask| stat(ask, &executor))).await;
                let Some(cache) = weak.upgrade() else { return };
                let views: Vec<_> = {
                    let mut cache = cache.borrow_mut();
                    let changed: HashSet<_> = batch.iter().zip(answers).filter_map(|(ask, answer)| {
                        cache.answer(ask, answer).then_some(&ask.session)
                    }).collect();
                    let mut views = Vec::new();
                    for id in changed {
                        if let Some(open) = cache.sessions.get_mut(id) {
                            open.revision += 1;
                            views.extend(open.views.values().cloned());
                        }
                    }
                    views
                };
                if !views.is_empty() {
                    let _ = cx.update(|cx| {
                        for view in views {
                            let _ = view.update(cx, |_, cx| cx.notify());
                        }
                    });
                }
            }
        }).detach();
    }
}

async fn stat(Ask { session, path, .. }: &Ask, executor: &BackgroundExecutor) -> Option<bool> {
    let result = transport::unary_result_timed::<Value>(
        "workspaceFiles/stat",
        json!({"workspaceFileScopeId": session, "path": path}),
        STAT_TIMEOUT,
        executor,
    ).await;
    // A directory is present too, although stat returns no file details for it.
    match result {
        Ok(_) => Some(true),
        Err(UnaryFailure::Remote(error)) => match error.get("code").and_then(Value::as_str) {
            Some("workspace-file/not-regular-file") => Some(true),
            Some("workspace-file/not-found") => Some(false),
            code => {
                log::warn!("workspaceFiles/stat {path}: {code:?}");
                None
            }
        },
        Err(UnaryFailure::Transport(message)) => {
            log::warn!("workspaceFiles/stat {path}: {message}");
            None
        }
    }
}

impl Hero {
    pub(super) fn sync_mention_view(&mut self, cx: &mut Context<Self>) {
        self.mention_view.follow(self.turn.session.as_deref(), cx);
    }

    /// Called on a real chat switch, not when the existing follow reconnects.
    pub(super) fn mentions_reopened(&mut self, cx: &mut Context<Self>) {
        self.sync_mention_view(cx);
        if let Some(session) = self.turn.session.as_deref()
            && let Some(cache) = cx.try_global::<Cache>()
        {
            cache.0.borrow_mut().refresh(session);
            cache.pump(cx);
        }
    }

    /// Called only after the follow receiver accepts a committed frame.
    pub(super) fn mention_event(&self, frame: Option<&SessionFollowFrame>, snapshot_end: Option<i64>, cx: &App) {
        if let Some(session) = self.turn.session.as_deref()
            && let Some(cache) = cx.try_global::<Cache>()
        {
            let refresh = match frame {
                Some(SessionFollowFrame::Event { event }) => cache.0.borrow_mut().committed_event(session, event),
                _ => snapshot_end.is_some_and(|seq| cache.0.borrow_mut().committed_end(session, seq)),
            };
            if refresh {
                cache.pump(cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{BATCH, KEPT_CHATS, Presence, SessionWireEvent, json, mentions, snapshot_turn_end};

    fn open() -> Presence {
        let mut presence = Presence::default();
        presence.sessions.entry("chat".into()).or_default();
        presence
    }

    fn event(kind: &str, seq: i64) -> SessionWireEvent {
        SessionWireEvent { event_type: kind.into(), seq, ..Default::default() }
    }

    #[test]
    fn a_missed_turn_end_refreshes_known_paths_once_on_reconnect() {
        let records = json!([
            {"event": {"seq": 4, "type": "turn/end"}},
            {"event": {"seq": 5, "type": "assistant/message"}},
            {"event": {"seq": 6, "type": "turn/end"}},
            {"event": {"seq": 7, "type": "assistant/message"}},
        ]);
        assert_eq!(snapshot_turn_end(&records, None), None, "initial open already refreshes");
        assert_eq!(snapshot_turn_end(&records, Some(6)), None, "no new turn end");
        let end = snapshot_turn_end(&records, Some(3)).unwrap();
        assert_eq!(end, 6, "one refresh covers both missed ends");
        let mut presence = open();
        assert!(!presence.present("chat", "notes.md"));
        let initial = presence.take_batch().pop().unwrap();
        assert!(!presence.answer(&initial, Some(false)));
        assert!(presence.committed_end("chat", end));
        let refreshed = presence.take_batch().pop().unwrap();
        assert_eq!(refreshed.path, "notes.md");
        assert!(presence.answer(&refreshed, Some(true)));
        assert!(!presence.committed_event("chat", &event("turn/end", end)));
        assert!(presence.take_batch().is_empty());
    }

    #[test]
    fn assistant_messages_do_not_restat_and_one_turn_end_checks_each_known_path() {
        let mut presence = open();
        let paths: HashSet<_> = (0..300).map(|i| format!("path-{i}.md")).collect();
        for path in &paths {
            assert!(!presence.present("chat", path));
        }
        while !presence.queued.is_empty() {
            for ask in presence.take_batch() {
                assert!(!presence.answer(&ask, Some(false)));
            }
        }
        for seq in 1..=2_000 {
            assert!(!presence.committed_event("chat", &event("assistant/message", seq)));
        }
        assert!(presence.take_batch().is_empty());
        let end = event("turn/end", 2_001);
        assert!(presence.committed_event("chat", &end));
        let mut refreshed = HashSet::new();
        while !presence.queued.is_empty() {
            let batch = presence.take_batch();
            assert!(batch.len() <= BATCH);
            assert!(!presence.committed_event("chat", &end), "another viewer already saw this end");
            for ask in batch {
                assert_eq!(ask.session, "chat");
                assert!(presence.answer(&ask, Some(true)));
                assert!(refreshed.insert(ask.path));
            }
        }
        assert_eq!(refreshed, paths);
    }

    #[test]
    fn a_link_follows_file_creation_and_deletion_at_turn_end() {
        let mut presence = open();
        assert!(!presence.present("chat", "notes.md"));
        let first = presence.take_batch().pop().unwrap();
        assert!(!presence.answer(&first, Some(false)));
        assert!(!presence.present("chat", "notes.md"));
        assert!(presence.take_batch().is_empty());
        assert!(!presence.committed_event("other chat", &event("turn/end", 1)));
        assert!(presence.take_batch().is_empty());
        assert!(presence.committed_event("chat", &event("turn/end", 1)));
        let created = presence.take_batch().pop().unwrap();
        assert!(presence.answer(&created, Some(true)));
        assert!(presence.present("chat", "notes.md"));
        assert!(presence.committed_event("chat", &event("turn/end", 3)));
        assert!(presence.present("chat", "notes.md"), "the link stays while the Host is asked");
        let deleted = presence.take_batch().pop().unwrap();
        assert!(presence.answer(&deleted, Some(false)));
        assert!(!presence.present("chat", "notes.md"));
    }

    #[test]
    fn errors_keep_the_answer_and_unchanged_answers_do_not_invalidate_rows() {
        let mut presence = open();
        presence.present("chat", "a.md");
        let failed = presence.take_batch().pop().unwrap();
        assert!(!presence.answer(&failed, None));
        assert!(!presence.present("chat", "a.md"));
        assert!(presence.take_batch().is_empty(), "no asking in a loop");
        presence.refresh("chat");
        presence.refresh("chat");
        let batch = presence.take_batch();
        assert_eq!(batch.len(), 1, "an unsent ask also serves the reopen");
        assert!(presence.answer(&batch[0], Some(true)));
        presence.refresh("chat");
        let refresh = presence.take_batch().pop().unwrap();
        assert!(!presence.answer(&refresh, Some(true)));
        assert!(!presence.answer(&refresh, None));
        assert!(presence.present("chat", "a.md"));
    }

    #[test]
    fn leaving_drops_queued_paths_and_old_answers_cannot_reach_a_reopened_chat() {
        let mut presence = open();
        presence.present("chat", "a.md");
        let old = presence.take_batch().pop().unwrap();
        presence.refresh("chat");
        assert!(presence.queued.iter().any(|ask| ask.path == "a.md"));
        presence.forget("chat");
        assert!(presence.take_batch().is_empty());
        assert!(!presence.present("chat", "a.md"));
        assert!(!presence.sessions.contains_key("chat"));
        presence.sessions.entry("chat".into()).or_default();
        presence.present("chat", "a.md");
        assert!(!presence.answer(&old, Some(true)));
        let new = presence.take_batch().pop().unwrap();
        assert!(presence.answer(&new, Some(true)));
        assert!(!presence.answer(&old, Some(false)));
        assert!(presence.present("chat", "a.md"));
    }

    #[test]
    fn the_answers_of_the_chats_left_last_stay_and_older_ones_go() {
        let mut presence = open();
        presence.present("chat", "a.md");
        let ask = presence.take_batch().pop().unwrap();
        assert!(presence.answer(&ask, Some(true)));
        presence.hidden("chat".into());
        presence.shown("chat");
        assert!(presence.present("chat", "a.md"), "its link shows at once on return");
        presence.hidden("chat".into());
        for n in 0..KEPT_CHATS {
            presence.sessions.entry(format!("other {n}")).or_default();
            presence.hidden(format!("other {n}"));
        }
        assert!(!presence.sessions.contains_key("chat"));
        assert_eq!(presence.sessions.len(), KEPT_CHATS);
    }

    fn paths(text: &str) -> Vec<String> {
        mentions(text).into_iter().map(|m| m.path).collect()
    }

    #[test]
    fn finds_plain_quoted_and_folder_mentions() {
        assert_eq!(paths("look at @demo_dir/calc.py, please"), ["demo_dir/calc.py"]);
        assert_eq!(paths("@\"a b.md\" and @src/"), ["a b.md", "src/"]);
        assert_eq!(paths("mail me@example.com or @ alone"), Vec::<String>::new());
        let found = mentions("see @src/");
        assert!(found[0].folder);
        assert_eq!(found[0].label, "src");
    }
}
