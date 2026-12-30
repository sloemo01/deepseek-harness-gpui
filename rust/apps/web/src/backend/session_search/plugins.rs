//! `ctx.sessionSearch` of 0.4.0 for the plugin worker
//! (`cordis/src/js_bridge/session_search.js`).
use std::sync::Weak;

use super::*;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsCompatFacade, JsHostServiceHandler};

struct Handler(Weak<BrowserBackend>);

/// Answer the plugin worker's `sessionSearch/*` calls.
pub(in super::super) fn connect(backend: &Arc<BrowserBackend>, services: &dsh_cordis::WeakServices) {
    if let Some(bridge) = services.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY) {
        bridge.bridge().add_host_service_handler(Arc::new(Handler(Arc::downgrade(backend))));
    }
}

/// Inclusive on both sides; a missing side is open.
#[derive(Clone, Copy, Default, Deserialize)]
struct Bounds {
    from: Option<f64>,
    to: Option<f64>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Scope {
    Global,
    Workspace { paths: Vec<String> },
}

/// `SessionSearchQuery` and `SessionSearchWithinQuery` together.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PluginQuery {
    #[serde(default)]
    query: Value,
    session_id: Option<String>,
    fields: Option<Vec<Field>>,
    limit: Option<f64>,
    scope: Option<Scope>,
    #[serde(default)]
    require_cwd: bool,
    include_session_ids: Option<HashSet<String>>,
    #[serde(default)]
    exclude_session_ids: HashSet<String>,
    /// `null` stands for an ordinary chat, which has no origin.
    origins: Option<Vec<Value>>,
    parent_sessions: Option<Vec<Option<String>>>,
    #[serde(default)]
    created_at: Bounds,
    #[serde(default, alias = "time")]
    event_time: Bounds,
    #[serde(default, alias = "seq")]
    event_seq: Bounds,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Options {
    prefer_content_excerpt: bool,
}

/// An error with the code a plugin reads, as the bridge passes it on.
fn refused(code: &str, message: impl std::fmt::Display) -> String {
    json!({ "code": format!("SESSION_SEARCH_{code}"), "message": message.to_string() }).to_string()
}

impl Bounds {
    fn checked(self, name: &str) -> Result<RangeInclusive<u64>, String> {
        let side = |value: Option<f64>, side: &str, open: u64| match value {
            None => Ok(open),
            Some(value) if value >= 0.0 && value.fract() == 0.0 && value <= 9_007_199_254_740_991.0 => Ok(value as u64),
            Some(_) => Err(refused("INVALID_FILTER", format!("{name}.{side} must be a non-negative safe integer"))),
        };
        Ok(side(self.from, "from", 0)?..=side(self.to, "to", u64::MAX)?)
    }
}

fn times(range: RangeInclusive<u64>) -> RangeInclusive<i64> {
    let time = |value: u64| i64::try_from(value).unwrap_or(i64::MAX);
    time(*range.start())..=time(*range.end())
}

impl PluginQuery {
    fn text(&self) -> Result<Query, String> {
        let text = self.query.as_str().ok_or_else(|| refused("INVALID_QUERY", "session-search query must be a string"))?;
        checked_query(text).map_err(|error| refused("INVALID_QUERY", error.message))
    }

    fn fields(&self) -> Result<Vec<Field>, String> {
        match &self.fields {
            None => Ok(Field::DEFAULT.to_vec()),
            Some(fields) if fields.is_empty() => Err(refused("INVALID_FILTER", "session-search fields must not be empty")),
            Some(fields) => Ok(fields.clone()),
        }
    }

    fn limit(&self, most: usize) -> Result<usize, String> {
        match self.limit {
            None => Ok(SESSION_SEARCH_RESULT_LIMIT),
            Some(limit) if limit.fract() == 0.0 && (1.0..=most as f64).contains(&limit) => Ok(limit as usize),
            Some(_) => {
                let message = format!("session-search limit must be an integer between 1 and {most}");
                Err(refused("INVALID_LIMIT", message))
            }
        }
    }
}

fn found(hit: &Hit) -> Value {
    let Hit { field, seq, time, excerpt, .. } = hit;
    json!({ "field": field, "seq": seq, "time": time, "snippet": excerpt.snippet, "highlights": excerpt.highlights })
}

impl BrowserBackend {
    async fn search_for_plugin(self: &Arc<Self>, query: PluginQuery, options: Options) -> Result<Value, String> {
        let created = query.created_at.checked("createdAt")?;
        // What a hit says of its chat, kept while the chats are chosen.
        let chosen: Arc<SyncMutex<HashMap<String, Value>>> = Arc::default();
        let search = Search {
            query: query.text()?,
            fields: query.fields()?,
            prefer_content: options.prefer_content_excerpt,
            archived: Archived::Include,
            rows_only: false,
            seen: HashSet::new(),
            limit: Some(query.limit(self.expanded_limit())?),
            only: Some(Only {
                seq: query.event_seq.checked("eventSeq")?,
                time: times(query.event_time.checked("eventTime")?),
                chat: Box::new({
                    let chosen = chosen.clone();
                    move |header| {
                        let id = header.id.as_str();
                        let parent = header.parent_session.as_ref().map(|parent| parent.as_str().to_owned());
                        let kept = match &query.scope {
                            Some(Scope::Workspace { paths }) => header.cwd.as_ref().is_some_and(|cwd| paths.contains(cwd)),
                            _ => header.cwd.is_some() || !query.require_cwd,
                        } && query.include_session_ids.as_ref().is_none_or(|ids| ids.contains(id))
                            && !query.exclude_session_ids.contains(id)
                            && query.origins.as_ref().is_none_or(|origins| origins.contains(&json!(header.origin)))
                            && query.parent_sessions.as_ref().is_none_or(|parents| parents.contains(&parent))
                            && created.contains(&header.created_at);
                        if kept {
                            let mut item = json!({ "sessionId": id, "createdAt": header.created_at });
                            if let Some(cwd) = &header.cwd {
                                item["cwd"] = json!(cwd);
                            }
                            if let Some(parent) = parent {
                                item["parentSession"] = json!(parent);
                            }
                            chosen.lock().expect("chosen chats poisoned").insert(id.to_owned(), item);
                        }
                        kept
                    }
                }),
            }),
        };
        let mut frames = Box::pin(self.search_frames(search));
        let mut items = Vec::new();
        while let Some(frame) = frames.next().await {
            match frame.map_err(|error| refused("SOURCE_UNAVAILABLE", error.message))? {
                Frame::Matches(hits) => {
                    let mut chosen = chosen.lock().expect("chosen chats poisoned");
                    items.extend(hits.iter().filter_map(|hit| {
                        let mut item = chosen.remove(&hit.chat)?;
                        if let Some(title) = &hit.title {
                            item["title"] = json!(title);
                        }
                        item["match"] = found(hit);
                        Some(item)
                    }));
                }
                Frame::Done { has_more, complete } => {
                    return Ok(json!({ "items": items, "hasMore": has_more, "complete": complete }));
                }
            }
        }
        Err(refused("INDEX_FAILED", "session search ended without an answer"))
    }

    async fn search_chat_for_plugin(&self, query: PluginQuery) -> Result<Value, String> {
        let chat = query.session_id.as_deref().filter(|id| !id.is_empty()).ok_or_else(|| {
            refused("INVALID_FILTER", "session-search sessionId must be a non-empty string")
        })?;
        let (text, limit) = (query.text()?, query.limit(self.expanded_limit())?);
        let mut ranking = Ranking::new(text, &query.fields()?, false)
            .within(query.event_seq.checked("seq")?, times(query.event_time.checked("time")?));
        let (header, events) = self
            .read_session(chat)
            .await
            .map_err(|_| refused("SESSION_NOT_FOUND", format!("session \"{chat}\" is not stored")))?;
        let hits = dsh_session_session_persistence::off_worker(|| {
            let mut text = ChatText::default();
            add_events(&mut text, &events);
            ranking.look_inside(chat, &text);
            ranking.take()
        });
        let items: Vec<_> = hits.iter().take(limit).map(found).collect();
        let mut answer = json!({ "sessionId": chat, "items": items, "hasMore": hits.len() > limit, "complete": true });
        if let Some(cwd) = header.cwd {
            answer["cwd"] = json!(cwd);
        }
        Ok(answer)
    }
}

#[async_trait::async_trait]
impl JsHostServiceHandler for Handler {
    async fn call(&self, service: &str, mut params: Value) -> Result<Option<Value>, String> {
        let Some(operation @ ("search" | "searchSession")) = service.strip_prefix("sessionSearch/") else {
            return Ok(None);
        };
        let backend = self.0.upgrade().ok_or_else(|| refused("CLOSED", "the session search was closed"))?;
        let query = PluginQuery::deserialize(params["query"].take()).map_err(|error| refused("INVALID_FILTER", error))?;
        if operation == "searchSession" {
            return backend.search_chat_for_plugin(query).await.map(Some);
        }
        let options = Options::deserialize(params["options"].take()).unwrap_or_default();
        backend.search_for_plugin(query, options).await.map(Some)
    }

    fn call_sync(&self, service: &str, _params: &Value) -> Option<Result<Value, String>> {
        (service == "sessionSearch/capabilities").then(|| {
            let most = self.0.upgrade().map_or(EXPANDED_LIMIT, |backend| backend.expanded_limit());
            Ok(json!({ "enabled": true, "indexedFields": Field::DEFAULT, "maxLimit": most }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Desk, answer, prompt, title};
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn a_plugin_searches_the_chats_it_chooses() {
        let desk = Desk::new().await;
        desk.store("old", 10, None, vec![title("Walrus"), prompt("go")]).await;
        desk.store("new", 20, None, vec![title("Two"), prompt("a walrus"), answer("walrus?", "the walrus")]).await;
        desk.store("helper", 30, Some(CoreOrigin::Subagent), vec![prompt("find the walrus")]).await;
        let handler = Handler(Arc::downgrade(&desk.backend));
        let ask = async |operation: &str, query: Value| {
            let params = json!({ "query": query, "options": { "preferContentExcerpt": true } });
            handler.call(&format!("sessionSearch/{operation}"), params).await.map(|answer| answer.expect("its own operation"))
        };
        let found = async |query: Value| {
            let answer = ask("search", query).await.unwrap();
            let mut ids: Vec<_> =
                answer["items"].as_array().unwrap().iter().map(|item| item["sessionId"].as_str().unwrap().to_owned()).collect();
            ids.sort_unstable();
            ids.join(" ")
        };

        assert_eq!(found(json!({ "query": "walrus" })).await, "helper new old");
        assert_eq!(found(json!({ "query": "walrus", "origins": [null] })).await, "new old");
        assert_eq!(found(json!({ "query": "walrus", "parentSessions": ["parent"] })).await, "helper");
        assert_eq!(found(json!({ "query": "walrus", "createdAt": { "from": 20 }, "excludeSessionIds": ["helper"] })).await, "new");
        assert_eq!(found(json!({ "query": "walrus", "includeSessionIds": [] })).await, "");
        assert_eq!(found(json!({ "query": "walrus", "scope": { "kind": "workspace", "paths": ["/elsewhere"] } })).await, "");
        assert_eq!(found(json!({ "query": "walrus", "fields": ["title"], "scope": { "kind": "global" } })).await, "old");
        assert_eq!(found(json!({ "query": "walrus", "fields": ["tool-result"] })).await, "");

        let one = ask("search", json!({ "query": "walrus", "includeSessionIds": ["new"] })).await.unwrap();
        let item = &one["items"][0];
        assert_eq!((&item["title"], &item["createdAt"]), (&json!("Two"), &json!(20)));
        assert_eq!((&item["match"]["field"], &item["match"]["snippet"]), (&json!("prompt"), &json!("a walrus")));
        assert_eq!((&one["hasMore"], &one["complete"]), (&json!(false), &json!(true)));

        let within = ask("searchSession", json!({ "sessionId": "new", "query": "walrus", "limit": 2 })).await.unwrap();
        let fields: Vec<_> = within["items"].as_array().unwrap().iter().map(|item| item["field"].clone()).collect();
        assert_eq!((fields, &within["hasMore"]), (vec![json!("prompt"), json!("response")], &json!(true)));

        for (operation, query, code) in [
            ("search", json!({ "query": " " }), "INVALID_QUERY"),
            ("search", json!({ "query": 5 }), "INVALID_QUERY"),
            ("search", json!({ "query": "walrus", "limit": 101 }), "INVALID_LIMIT"),
            ("search", json!({ "query": "walrus", "fields": [] }), "INVALID_FILTER"),
            ("search", json!({ "query": "walrus", "eventSeq": { "from": -1 } }), "INVALID_FILTER"),
            ("searchSession", json!({ "query": "walrus", "sessionId": "nobody" }), "SESSION_NOT_FOUND"),
        ] {
            let error: Value = serde_json::from_str(&ask(operation, query).await.unwrap_err()).unwrap();
            assert_eq!(error["code"], format!("SESSION_SEARCH_{code}"));
        }
    }
}
