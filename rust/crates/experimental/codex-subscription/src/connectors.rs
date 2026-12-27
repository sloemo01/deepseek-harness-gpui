//! ChatGPT connectors (connectors.js): the tools of every app the account has
//! connected in ChatGPT, listed and run over one hosted MCP endpoint.
use crate::{accounts::AccountError, diagnostics::Area, provider::{Subscription, USER_AGENT}};
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

const ENDPOINT: &str = "https://chatgpt.com/backend-api/ps/mcp";
const LIST_TTL: Duration = Duration::from_secs(600);
pub const LIST_TIMEOUT: Duration = Duration::from_secs(30);
pub const CALL_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_PAGES: usize = 10;
const MAX_TEXT: usize = 40_000;
pub const MAX_SCHEMA: usize = 20_000;
const MAX_RESPONSE: usize = 16 * 1024 * 1024;
/// Account, safety and ChatGPT-internal tools are not for a coding agent.
const BLOCKED: [&str; 8] = [
    "safety_settings.",
    "plugin_management.",
    "plugin_creator.",
    "hotline.",
    "search_service.",
    "codex_document_control.",
    "pets.",
    "chatgpt_space.",
];

const OFF: &str = "ChatGPT connectors are turned off in the plugin settings";
const SIGNED_OUT: &str = "ChatGPT subscription is not signed in";
const MOVED: &str = "ChatGPT connector account or permissions changed; run the tool again";
const UNAUTHORIZED: &str = "Could not authorize the selected ChatGPT connector account; check the connection or renew its sign-in";

#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub name: String,
    pub connector: String,
    pub description: String,
    pub read_only: bool,
    pub schema: Value,
}

/// The account and permission one operation runs under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub id: String,
    pub mode: String,
    fixed: bool,
}

#[derive(Default)]
pub(crate) struct Connectors {
    /// One load at a time; a list belongs to the route it was read under.
    cache: tokio::sync::Mutex<Option<(Route, Instant, Arc<Vec<Tool>>)>>,
    next: AtomicU64,
}
impl Connectors {
    pub async fn clear(&self) {
        *self.cache.lock().await = None;
    }
}

pub fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.into();
    }
    text.chars().take(max - 1).chain(['…']).collect()
}
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse(result: &Value) -> Result<Vec<Tool>, String> {
    let rows = result["tools"]
        .as_array()
        .ok_or("ChatGPT returned a malformed connector list")?;
    Ok(rows
        .iter()
        .filter_map(|raw| {
            let name = raw["name"]
                .as_str()
                .filter(|name| (1..=128).contains(&name.encode_utf16().count()))?;
            if BLOCKED.iter().any(|prefix| name.starts_with(prefix)) {
                return None;
            }
            let connector = raw["_meta"]["connector_name"]
                .as_str()
                .map(one_line)
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| name.split('.').next().unwrap_or(name).into());
            Some(Tool {
                name: name.into(),
                connector: clip(&connector, 80),
                description: clip(&one_line(raw["description"].as_str().unwrap_or_default()), 600),
                read_only: raw["annotations"]["readOnlyHint"] == true,
                schema: if raw["inputSchema"].is_object() {
                    raw["inputSchema"].clone()
                } else {
                    json!({"type":"object"})
                },
            })
        })
        .collect())
}

/// The JSON-RPC answer in a plain or an event-stream body.
fn message(event_stream: bool, body: &str) -> Result<Value, String> {
    let found = if event_stream {
        body.replace("\r\n", "\n")
            .split("\n\n")
            .filter_map(|block| {
                let data = block
                    .lines()
                    .filter_map(|line| line.strip_prefix("data:"))
                    .map(str::trim_start)
                    .collect::<Vec<_>>()
                    .join("\n");
                serde_json::from_str::<Value>(&data).ok()
            })
            .filter(|value| ["id", "result", "error"].iter().any(|key| value.get(key).is_some()))
            .last()
    } else {
        serde_json::from_str(body).ok()
    };
    found
        .filter(Value::is_object)
        .ok_or_else(|| "ChatGPT returned an unreadable connector response".into())
}

/// Tools matching plain words by name, connector and description.
pub fn search(tools: &[Tool], query: &str, limit: usize) -> Vec<Tool> {
    let query = query.to_lowercase();
    let words: Vec<_> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let mut hits: Vec<_> = tools
        .iter()
        .filter_map(|tool| {
            let fields = [
                (tool.name.to_lowercase(), 3u32),
                (tool.connector.to_lowercase(), 2),
                (tool.description.to_lowercase(), 1),
            ];
            let score: u32 = words
                .iter()
                .flat_map(|word| fields.iter().filter(|(text, _)| text.contains(*word)))
                .map(|(_, weight)| weight)
                .sum();
            (score > 0).then_some((score, tool))
        })
        .collect();
    hits.sort_by_key(|(score, tool)| (Reverse(*score), tool.name.clone()));
    hits.into_iter()
        .take(limit)
        .map(|(_, tool)| tool.clone())
        .collect()
}

/// The connected apps with how many tools each has.
pub fn summary(tools: &[Tool]) -> Value {
    let mut groups = BTreeMap::<&str, (u32, u32)>::new();
    for tool in tools {
        let group = groups.entry(&tool.connector).or_default();
        group.0 += 1;
        group.1 += u32::from(tool.read_only);
    }
    groups
        .into_iter()
        .map(|(connector, (tools, read_only))| {
            json!({"connector":connector,"tools":tools,"readOnly":read_only})
        })
        .collect()
}

/// What the model sees of a connector's answer. Apps put the real answer in
/// `structuredContent` and often leave only "Action completed." as text.
fn answer(result: &Value) -> Value {
    let parts = result["content"].as_array().map_or(&[][..], Vec::as_slice);
    let texts: Vec<_> = parts
        .iter()
        .filter(|part| part["type"] == "text")
        .filter_map(|part| part["text"].as_str())
        .collect();
    let omitted = parts.len() - texts.len();
    let text = texts.join("\n");
    let length = text.chars().count();
    let mut out = json!({"isError":result["isError"] == true,"text":clip(&text, MAX_TEXT)});
    if result["structuredContent"].is_object() {
        let room = MAX_TEXT.saturating_sub(length);
        let structured = result["structuredContent"].to_string();
        if structured.chars().count() <= room {
            out["structured"] = result["structuredContent"].clone();
        } else {
            out["structuredText"] = json!(clip(&structured, room.max(2_000)));
            out["truncated"] = json!(true);
        }
    }
    if length > MAX_TEXT {
        out["truncated"] = json!(true);
    }
    if omitted > 0 {
        out["omittedNonText"] = json!(omitted);
    }
    out
}

impl Subscription {
    fn connector_choice(&self) -> (String, String) {
        let prefs = self.tool_settings();
        let read = |key: &str| prefs[key].as_str().unwrap_or_default().to_owned();
        (read("connectorAccount"), read("connectors"))
    }

    /// Settle the account and mode for one tool operation.
    pub async fn open_connectors(&self) -> Result<Route, String> {
        let (account, mode) = self.connector_choice();
        if !matches!(mode.as_str(), "read" | "ask" | "write") {
            return Err(OFF.into());
        }
        let fixed = !account.is_empty();
        let id = if fixed {
            account
        } else {
            self.accounts
                .selected_id()
                .await
                .ok()
                .flatten()
                .ok_or(SIGNED_OUT)?
        };
        let route = Route { id, mode, fixed };
        self.check_route(&route).await?;
        Ok(route)
    }

    /// Refuse when the settings or the signed-in accounts moved since `open`.
    async fn check_route(&self, route: &Route) -> Result<(), String> {
        let (account, mode) = self.connector_choice();
        let chosen = if route.fixed { route.id.as_str() } else { "" };
        if account != chosen || mode != route.mode {
            return Err(MOVED.into());
        }
        if route.fixed {
            let ids = self.accounts.slot_ids().await.unwrap_or_default();
            if !ids.contains(&route.id) {
                return Err("The fixed ChatGPT connector account is no longer signed in; choose another account in Web & tools".into());
            }
        } else if self.accounts.selected_id().await.ok().flatten().as_ref() != Some(&route.id) {
            return Err("The active ChatGPT connector account changed; run the tool again".into());
        }
        Ok(())
    }

    async fn connector_rpc(
        &self,
        route: &Route,
        method: &str,
        params: Value,
        limit: Duration,
        verify: bool,
    ) -> Result<Value, String> {
        self.check_route(route).await?;
        let access = self
            .accounts
            .for_slot(Some(&route.id))
            .await
            .map_err(|error| match error {
                AccountError::SignedOut => SIGNED_OUT,
                _ => UNAUTHORIZED,
            })?;
        self.check_route(route).await?;
        let id = self.connectors.next.fetch_add(1, Ordering::Relaxed) + 1;
        let send = async {
            let mut response = self
                .client
                .post(ENDPOINT)
                .bearer_auth(&access.token)
                .header("chatgpt-account-id", &access.account_id)
                .header("accept", "application/json, text/event-stream")
                .header("x-openai-product-sku", "codex")
                .header("originator", "pi")
                .header("user-agent", USER_AGENT)
                .json(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
                .send()
                .await
                .map_err(|_| "Could not reach ChatGPT connectors".to_owned())?;
            let status = response.status();
            let stream = response
                .headers()
                .get("content-type")
                .and_then(|value| value.to_str().ok())
                .is_some_and(|kind| kind.contains("text/event-stream"));
            let challenged = response.headers().contains_key("cf-mitigated");
            if !status.is_success() {
                return Err(match status.as_u16() {
                    401 => "ChatGPT sign-in needs to be renewed".into(),
                    403 if challenged => "ChatGPT blocked this request before it reached your account (HTTP 403); your sign-in is fine, try again later or check your network, proxy or VPN".into(),
                    403 => "ChatGPT does not offer connectors to this account".into(),
                    code => format!("ChatGPT connectors request failed (HTTP {code})"),
                });
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|_| "ChatGPT connector response was interrupted".to_owned())?
            {
                if bytes.len() + chunk.len() > MAX_RESPONSE {
                    return Err("ChatGPT connector response is too large".into());
                }
                bytes.extend_from_slice(&chunk);
            }
            message(stream, &String::from_utf8_lossy(&bytes))
        };
        let attempt = self.evidence.start(Area::Connectors);
        let answer = match tokio::time::timeout(limit, send).await {
            Ok(Ok(answer)) => {
                attempt.finish(true);
                answer
            }
            Ok(Err(message)) => {
                attempt.finish(false);
                return Err(message);
            }
            Err(_) => {
                attempt.fail("TIMEOUT", None);
                return Err("ChatGPT connectors took too long to answer".into());
            }
        };
        if verify {
            self.check_route(route).await?;
        }
        if answer["error"].is_object() {
            let error = &answer["error"];
            let text = match (&error["message"], &error["code"]) {
                (Value::String(text), _) => one_line(text),
                (_, Value::Null) => "failed".into(),
                (_, code) => code.to_string(),
            };
            return Err(format!("Connector error: {}", clip(&text, 200)));
        }
        Ok(answer["result"].clone())
    }

    pub async fn connector_tools(&self, route: &Route) -> Result<Arc<Vec<Tool>>, String> {
        let mut cache = self.connectors.cache.lock().await;
        if let Some((owner, at, tools)) = &*cache
            && owner == route
            && at.elapsed() < LIST_TTL
        {
            return Ok(tools.clone());
        }
        let mut tools = Vec::new();
        let mut params = json!({});
        for _ in 0..MAX_PAGES {
            let page = self
                .connector_rpc(route, "tools/list", params, LIST_TIMEOUT, false)
                .await?;
            tools.extend(parse(&page)?);
            let Some(cursor) = page["nextCursor"].as_str().filter(|next| !next.is_empty()) else {
                break;
            };
            params = json!({"cursor":cursor});
        }
        self.check_route(route).await?;
        let tools = Arc::new(tools);
        *cache = Some((route.clone(), Instant::now(), tools.clone()));
        Ok(tools)
    }

    pub async fn find_connector_tool(&self, route: &Route, name: &str) -> Result<Tool, String> {
        self.connector_tools(route)
            .await?
            .iter()
            .find(|tool| tool.name == name)
            .cloned()
            .ok_or_else(|| {
                "Unknown connector tool; use chatgpt_connectors_search to find the exact name".into()
            })
    }

    /// Run one tool. A write that was already sent keeps its receipt even if
    /// the account changes meanwhile.
    pub async fn call_connector(
        &self,
        route: &Route,
        tool: &Tool,
        arguments: &Value,
    ) -> Result<Value, String> {
        let result = self
            .connector_rpc(
                route,
                "tools/call",
                json!({"name":tool.name,"arguments":arguments}),
                CALL_TIMEOUT,
                tool.read_only,
            )
            .await?;
        Ok(answer(&result))
    }

    /// The account's name for the approval prompt, numbered when names repeat.
    pub async fn connector_account(&self, route: &Route) -> Result<String, String> {
        let status = self.rpc("status", Value::Null).await;
        self.check_route(route).await?;
        let accounts = status["value"]["accounts"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let label = |row: &Value| one_line(row["label"].as_str().unwrap_or_default());
        let index = accounts
            .iter()
            .position(|row| row["id"] == route.id.as_str())
            .ok_or("The selected ChatGPT connector account is no longer signed in")?;
        let name = label(&accounts[index]);
        let repeated = accounts.iter().filter(|row| label(row) == name).count() > 1;
        Ok(if repeated {
            format!("{name} (account {})", index + 1)
        } else {
            name
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools() -> Vec<Tool> {
        parse(&json!({"tools":[
            {"name":"gmail.search_emails","description":"Search  mail\nby query","annotations":{"readOnlyHint":true},"_meta":{"connector_name":"Gmail"}},
            {"name":"gmail.send","description":"Send an email","_meta":{"connector_name":"Gmail"}},
            {"name":"github.search_issues","description":"Find issues","annotations":{"readOnlyHint":true}},
            {"name":"safety_settings.update","description":"hidden"},
            {"name":""},
            {"name":7}
        ]}))
        .unwrap()
    }

    #[test]
    fn the_list_hides_internal_tools_and_names_each_app() {
        let tools = tools();
        assert_eq!(tools.len(), 3);
        assert_eq!(tools[0].description, "Search mail by query");
        assert_eq!(tools[2].connector, "github");
        assert_eq!(tools[2].schema, json!({"type":"object"}));
        assert_eq!(
            summary(&tools),
            json!([{"connector":"Gmail","tools":2,"readOnly":1},{"connector":"github","tools":1,"readOnly":1}])
        );
        assert!(parse(&json!({})).is_err());
    }

    #[test]
    fn plain_words_rank_names_over_descriptions() {
        let names = |query: &str, limit| {
            search(&tools(), query, limit)
                .into_iter()
                .map(|tool| tool.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names("Gmail search", 15),
            ["gmail.search_emails", "gmail.send", "github.search_issues"]
        );
        assert_eq!(names("issues", 15), ["github.search_issues"]);
        assert_eq!(names("gmail", 1), ["gmail.search_emails"]);
        assert!(names(" - ", 15).is_empty());
    }

    #[test]
    fn answers_arrive_as_json_or_as_an_event_stream() {
        let stream = "event: message\r\ndata: {\"method\":\"progress\"}\r\n\r\ndata: {\"id\":1,\r\ndata: \"result\":{\"ok\":true}}\r\n\r\n";
        assert_eq!(message(true, stream).unwrap()["result"]["ok"], true);
        assert_eq!(message(false, "{\"id\":2}").unwrap()["id"], 2);
        assert!(message(false, "[]").is_err());
        assert!(message(true, "data: nope\n\n").is_err());
    }

    #[test]
    fn long_structured_answers_are_cut_and_marked() {
        let short = answer(&json!({"content":[{"type":"text","text":"Action completed."},{"type":"image"}],"structuredContent":{"a":1}}));
        assert_eq!(
            short,
            json!({"isError":false,"text":"Action completed.","structured":{"a":1},"omittedNonText":1})
        );
        let long = answer(
            &json!({"isError":true,"content":[{"type":"text","text":"x".repeat(MAX_TEXT + 5)}],"structuredContent":{"a":"y".repeat(3_000)}}),
        );
        assert_eq!(long["isError"], true);
        assert_eq!(long["truncated"], true);
        assert_eq!(long["text"].as_str().unwrap().chars().count(), MAX_TEXT);
        assert_eq!(
            long["structuredText"].as_str().unwrap().chars().count(),
            2_000
        );
    }
}
