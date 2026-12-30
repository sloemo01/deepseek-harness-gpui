//! Search over the stored chats: `session/searchStream` and the older
//! `session/search`.
//!
//! Chats whose text is prepared ([`TextCache`]) and chats that are loaded are
//! looked through first, in one pass. The remaining logs are read one at a
//! time, newest chat first, and their text is kept for the next search. So
//! nothing is prepared before someone searches.
use super::*;
use dsh_session_search::{ChatText, Field, Hit, Query, Ranking, TextCache};
use std::ops::RangeInclusive;
use tokio::sync::mpsc;

pub(super) mod plugins;

/// The most chats one answer lists, unless the profile says otherwise.
const EXPANDED_LIMIT: usize = 100;
/// What was found so far is sent on when a pass takes longer than this.
const BATCH_EVERY: Duration = Duration::from_millis(250);
/// The blocking search pauses here while the caller is not pulling its results.
const QUEUED_PASSES: usize = 64;
const QUERY_UNITS: usize = 500;

/// The searchable text of the chats.
pub(super) struct ChatTexts {
    cache: TextCache,
    /// The text of loaded chats, extended as they grow.
    live: Arc<SyncMutex<HashMap<String, LiveText>>>,
    /// `searchExpandedLimit`, read when a search first needs it.
    expanded_limit: std::sync::OnceLock<usize>,
}

struct LiveText {
    chat: u64,
    events: usize,
    text: Arc<ChatText>,
}

/// `session/searchStream` request.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SearchStreamRequest {
    query: String,
    #[serde(default)]
    archived: Archived,
    /// Ask for up to `searchExpandedLimit` chats instead of the first page.
    #[serde(default)]
    expanded: bool,
    /// Chats an earlier page delivered.
    #[serde(default)]
    seen: Vec<String>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Archived {
    #[default]
    Exclude,
    Include,
    Only,
}

struct Search {
    query: Query,
    fields: Vec<Field>,
    prefer_content: bool,
    archived: Archived,
    /// Leave out subagents and side chats, which are no sidebar rows.
    rows_only: bool,
    seen: HashSet<String>,
    /// `None` for the profile's `searchExpandedLimit`.
    limit: Option<usize>,
    only: Option<Only>,
}

/// What else a plugin's search asks of a chat and of the text in it.
struct Only {
    chat: Box<dyn Fn(&CoreSessionHeader) -> bool + Send + Sync>,
    seq: RangeInclusive<u64>,
    time: RangeInclusive<i64>,
}

enum Frame {
    Matches(Vec<Hit>),
    Done { has_more: bool, complete: bool },
}

enum Text {
    Loaded(LiveSession),
    Stored { revision: String },
}

enum Pass {
    Found(Vec<Hit>),
    /// A chat without prepared text, and the state of its log.
    Missing(String, String),
}

impl ChatTexts {
    pub(super) fn new(state_root: &Path) -> Self {
        Self {
            cache: TextCache::new(state_root.join("cache").join("session-search")),
            live: Arc::default(),
            expanded_limit: Default::default(),
        }
    }

    /// Remove the text of a deleted chat.
    pub(super) fn forget(&self, chat: &str) {
        self.live.lock().expect("live texts poisoned").remove(chat);
        self.cache.forget(chat);
    }

    fn scan_prepared(
        &self,
        chats: Vec<(String, Text)>,
        mut ranking: Ranking,
    ) -> (mpsc::Receiver<Pass>, tokio::task::JoinHandle<Ranking>) {
        let (sender, passes) = mpsc::channel(QUEUED_PASSES);
        let (cache, live) = (self.cache.clone(), self.live.clone());
        let looking = tokio::task::spawn_blocking(move || {
            let mut sent = std::time::Instant::now();
            for (chat, text) in chats {
                // A newer search has taken this one's place.
                if sender.is_closed() {
                    return ranking;
                }
                let text = match text {
                    Text::Loaded(session) => loaded_text(&live, &chat, &session),
                    Text::Stored { revision } => match cache.read(&chat, &revision) {
                        Some(text) => Arc::new(text),
                        None => {
                            if sender.blocking_send(Pass::Missing(chat, revision)).is_err() {
                                return ranking;
                            }
                            continue;
                        }
                    },
                };
                ranking.look(&chat, &text);
                if sent.elapsed() > BATCH_EVERY {
                    if sender.blocking_send(Pass::Found(ranking.take())).is_err() {
                        return ranking;
                    }
                    sent = std::time::Instant::now();
                }
            }
            let _ = sender.blocking_send(Pass::Found(ranking.take()));
            ranking
        });
        (passes, looking)
    }
}

/// The text of a loaded chat, reading only the events since the last search.
fn loaded_text(live: &SyncMutex<HashMap<String, LiveText>>, chat: &str, session: &LiveSession) -> Arc<ChatText> {
    let mut live = live.lock().expect("live texts poisoned");
    let known = live
        .entry(chat.to_owned())
        .or_insert_with(|| LiveText { chat: session.token(), events: 0, text: Arc::default() });
    if known.chat != session.token() || known.events > session.len() {
        *known = LiveText { chat: session.token(), events: 0, text: Arc::default() };
    }
    let new = session.events_from(known.events, session.len().saturating_sub(known.events));
    if !new.is_empty() {
        known.events += new.len();
        add_events(Arc::make_mut(&mut known.text), &new);
    }
    known.text.clone()
}

fn add_events(text: &mut ChatText, events: &[EventEnvelope]) {
    for event in events {
        text.add(&event.kind, event.seq.get(), event.time, &event.data);
    }
}

fn checked_query(query: &str) -> Result<Query, RemoteFailure> {
    let query = query.trim();
    if query.is_empty() {
        return Err(bad_request("session search query must not be empty"));
    }
    if query.encode_utf16().count() > QUERY_UNITS {
        return Err(bad_request("session search query must contain at most 500 UTF-16 code units"));
    }
    if query.contains('\0') {
        return Err(bad_request("session search query must not contain NUL"));
    }
    Query::new(query).ok_or_else(|| bad_request("session search query must name something to find"))
}

/// `searchExpandedLimit` of the session-controller row, from 1 to 1000.
fn configured_limit(rows: &[Value]) -> usize {
    dsh_vendor_include::units::u102a::flatten(rows)
        .values()
        .find(|row| row.options["name"] == "@deepseek-ai/dsh-api-session-controller")
        .and_then(|row| row.options["config"]["searchExpandedLimit"].as_u64())
        .filter(|limit| (1..=1000).contains(limit))
        .map_or(EXPANDED_LIMIT, |limit| limit as usize)
}

impl BrowserBackend {
    fn expanded_limit(&self) -> usize {
        *self.chat_texts.expanded_limit.get_or_init(|| {
            crate::plugin_inventory::composed_rows(&self.plugin_profile_dir)
                .map_or(EXPANDED_LIMIT, |rows| configured_limit(&rows))
        })
    }

    /// Chats whose title or messages hold every word of the query.
    pub(super) async fn session_search(self: &Arc<Self>, request: SessionSearchRequest) -> Result<Value, RemoteFailure> {
        let mut frames = Box::pin(self.search_frames(Search {
            query: checked_query(&request.query)?,
            fields: vec![Field::Title, Field::Prompt, Field::Response],
            prefer_content: false,
            archived: Archived::Include,
            rows_only: false,
            seen: HashSet::new(),
            limit: Some(SESSION_SEARCH_RESULT_LIMIT),
            only: None,
        }));
        let mut items = Vec::new();
        let mut has_more = false;
        while let Some(frame) = frames.next().await {
            match frame? {
                Frame::Matches(hits) => items.extend(hits.into_iter().map(|hit| SessionSearchItem {
                    session_id: hit.chat.as_str().into(),
                    snippet: hit.excerpt.snippet,
                })),
                Frame::Done { has_more: more, .. } => has_more = more,
            }
        }
        encode(SessionSearchValue { items, has_more })
    }

    /// `matches` batches, best first within each, then one `done`.
    pub(super) fn session_search_stream(
        self: &Arc<Self>,
        request: SearchStreamRequest,
    ) -> Result<BoxStream<'static, Result<Option<Value>, RemoteFailure>>, RemoteFailure> {
        let frames = self.search_frames(Search {
            query: checked_query(&request.query)?,
            fields: Field::DEFAULT.to_vec(),
            prefer_content: true,
            archived: request.archived,
            rows_only: true,
            seen: request.seen.into_iter().collect(),
            limit: (!request.expanded).then_some(SESSION_SEARCH_RESULT_LIMIT),
            only: None,
        });
        Ok(frames
            .map(|frame| {
                Ok(Some(match frame? {
                    Frame::Matches(hits) => json!({ "type": "matches", "items": hits.iter().map(item).collect::<Vec<_>>() }),
                    Frame::Done { has_more, complete } => {
                        let mut done = json!({ "type": "done", "hasMore": has_more, "available": true, "complete": complete });
                        // The sweep is over; asking again would not add the chats that failed.
                        if !complete {
                            done["progress"] = json!({ "state": "settled" });
                        }
                        done
                    }
                }))
            })
            .boxed())
    }

    fn search_frames(
        self: &Arc<Self>,
        search: Search,
    ) -> impl futures::Stream<Item = Result<Frame, RemoteFailure>> + Send + 'static {
        let backend = self.clone();
        stream! {
            let chats = match backend.searched_chats(&search).await {
                Ok(chats) => chats,
                Err(error) => {
                    yield Err(error);
                    return;
                }
            };
            let mut left = search.limit.unwrap_or_else(|| backend.expanded_limit());
            let mut has_more = false;
            let mut page = |mut hits: Vec<Hit>| {
                has_more |= hits.len() > left;
                hits.truncate(left);
                left -= hits.len();
                (hits, has_more)
            };
            let mut more = false;
            let mut ranking = Ranking::new(search.query, &search.fields, search.prefer_content);
            if let Some(Only { seq, time, .. }) = search.only {
                ranking = ranking.within(seq, time);
            }
            let (mut passes, looking) = backend.chat_texts.scan_prepared(chats, ranking);
            let mut missing = Vec::new();
            while let Some(pass) = passes.recv().await {
                match pass {
                    Pass::Missing(chat, revision) => missing.push((chat, revision)),
                    Pass::Found(hits) => {
                        let (hits, over) = page(hits);
                        more = over;
                        if !hits.is_empty() {
                            yield Ok(Frame::Matches(hits));
                        }
                    }
                }
            }
            let mut ranking = match looking.await {
                Ok(ranking) => ranking,
                Err(error) => {
                    yield Err(failure("gateway/internal", format!("session search failed: {error}")));
                    return;
                }
            };
            let mut complete = true;
            for (chat, revision) in missing {
                // The page is full; the next search reads on.
                if more {
                    break;
                }
                let Ok((_, events)) = backend.read_session(&chat).await else {
                    complete = false;
                    continue;
                };
                let hits = dsh_session_session_persistence::off_worker(|| {
                    let mut text = ChatText::default();
                    add_events(&mut text, &events);
                    drop(events);
                    if let Err(error) = backend.chat_texts.cache.write(&chat, &revision, &text) {
                        tracing::debug!("keeping the searchable text of \"{chat}\" failed: {error}");
                    }
                    ranking.look(&chat, &text);
                    ranking.take()
                });
                let (hits, over) = page(hits);
                more = over;
                if !hits.is_empty() {
                    yield Ok(Frame::Matches(hits));
                }
            }
            yield Ok(Frame::Done { has_more: more, complete });
        }
    }

    /// The chats a search covers, newest first.
    async fn searched_chats(&self, search: &Search) -> Result<Vec<(String, Text)>, RemoteFailure> {
        let snapshots =
            self.persistence.list().await.map_err(|error| failure("session/list-failed", error.to_string()))?;
        let known: HashSet<&str> = snapshots.iter().map(|snapshot| snapshot.header.id.as_str()).collect();
        self.chat_texts.cache.keep_only(&known);
        self.chat_texts
            .live
            .lock()
            .expect("live texts poisoned")
            .retain(|chat, _| self.runtime.materialized_session(&chat.as_str().into()).is_some());
        let hidden = self.trash_hidden(&snapshots.iter().map(|snapshot| &snapshot.header).collect::<Vec<_>>());
        let archived: HashSet<String> =
            self.workspace.archived_session_ids().into_iter().map(|id| id.as_str().to_owned()).collect();
        let mut chats: Vec<_> = snapshots
            .iter()
            .filter(|snapshot| {
                let header = &snapshot.header;
                let id = header.id.as_str();
                search.only.as_ref().map_or(header.cwd.is_some(), |only| (only.chat)(header))
                    && !hidden.contains(id)
                    && !search.seen.contains(id)
                    && (!search.rows_only || matches!(header.origin, None | Some(CoreOrigin::Rewind)))
                    && match search.archived {
                        Archived::Include => true,
                        Archived::Exclude => !archived.contains(id),
                        Archived::Only => archived.contains(id),
                    }
            })
            .collect();
        chats.sort_by_key(|snapshot| std::cmp::Reverse(snapshot.header.created_at));
        Ok(chats
            .into_iter()
            .map(|snapshot| {
                let text = self.runtime.materialized_session(&snapshot.header.id).map_or_else(
                    || Text::Stored { revision: snapshot.revision.as_str().to_owned() },
                    Text::Loaded,
                );
                (snapshot.header.id.as_str().to_owned(), text)
            })
            .collect())
    }
}

fn item(hit: &Hit) -> Value {
    let mut item = json!({
        "sessionId": hit.chat,
        "field": hit.field,
        "snippet": hit.excerpt.snippet,
        "highlights": hit.excerpt.highlights,
    });
    if let Some(title) = &hit.title {
        item["title"] = json!(title);
    }
    item
}

#[cfg(test)]
#[path = "session_search_tests.rs"]
mod tests;
