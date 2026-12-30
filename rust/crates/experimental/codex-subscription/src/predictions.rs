//! Suggested next messages (composer-predictions.js). One isolated request per
//! finished turn; it has no tools and never touches the chat itself.
use crate::{accounts::Access, preferences::valid_key, provider::USER_AGENT};
use dsh_llm_llm::suggestion::{as_typed, clean};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::OnceCell;

const KEPT: Duration = Duration::from_secs(300);
const INSTRUCTIONS: &str = "Predict a follow-up message from the user, using the conversation. \
Return only the requested JSON. Do not call tools or perform tasks. \
Write it the way the user types in this conversation: same language, casing, punctuation and slang, \
no line breaks, at most 260 characters, never as an offer from the assistant.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    Invalid,
    Failed,
    /// The account or the setting changed while the request ran.
    Stale,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Input {
    session_id: String,
    turn_id: String,
    pub model: String,
    messages: Vec<Message>,
}
#[derive(Deserialize, Serialize)]
struct Message {
    role: String,
    text: String,
}
fn units(text: &str) -> usize {
    text.encode_utf16().count()
}
impl Input {
    pub fn read(payload: &Value) -> Result<Self, Refusal> {
        let input = Self::deserialize(payload).map_err(|_| Refusal::Invalid)?;
        let id = |id: &str| !id.is_empty() && units(id) <= 512;
        let rows = &input.messages;
        let known = |row: &Message| matches!(row.role.as_str(), "user" | "assistant") && !row.text.trim().is_empty();
        let fits = (2..=12).contains(&rows.len())
            && rows.iter().all(known)
            && rows.iter().map(|row| units(&row.text)).sum::<usize>() <= 24_000
            && rows.last().is_some_and(|row| row.role == "assistant")
            && rows.iter().any(|row| row.role == "user");
        if valid_key(&input.model) && id(&input.session_id) && id(&input.turn_id) && fits {
            Ok(input)
        } else {
            Err(Refusal::Invalid)
        }
    }
    /// What the person typed, newest last.
    fn typed(&self) -> Vec<String> {
        self.messages.iter().filter(|message| message.role == "user").map(|message| message.text.clone()).collect()
    }
    fn body(&self, config: &Config, metadata: &str) -> Value {
        let row = |role: &str, text: &str| {
            let kind = if role == "user" { "input_text" } else { "output_text" };
            json!({"role":role,"content":[{"type":kind,"text":text}]})
        };
        let mut input: Vec<Value> = self.messages.iter().map(|message| row(&message.role, &message.text)).collect();
        input.push(row("user", config.prompt.as_deref().unwrap_or_default()));
        let effort = match config.prediction_reasoning_effort.as_str() {
            Some(effort @ ("none" | "minimal" | "low" | "medium" | "high" | "xhigh")) => effort,
            _ => "high",
        };
        json!({"model":self.model,"instructions":INSTRUCTIONS,"input":input,"reasoning":{"effort":effort},
            "tools":[],"tool_choice":"none","parallel_tool_calls":false,"store":false,"stream":true,
            "include":["reasoning.encrypted_content"],
            "text":{"format":{"type":"json_schema","name":"composer_prediction","strict":true,
                "schema":{"type":"object","properties":{"suggestion":{"type":["string","null"]}},
                    "required":["suggestion"],"additionalProperties":false}}},
            "client_metadata":{"x-codex-turn-metadata":metadata}})
    }
}

/// What the account may use; it can change without a client update.
#[derive(Deserialize)]
struct Config {
    is_enabled: bool,
    prompt: Option<String>,
    #[serde(default)]
    unsupported_models: Vec<String>,
    #[serde(default)]
    prediction_reasoning_effort: Value,
}
impl Config {
    fn read(bytes: &[u8]) -> Option<Self> {
        let config: Self = serde_json::from_slice(bytes).ok()?;
        let prompt = config.prompt.as_deref().is_some_and(|prompt| !prompt.is_empty() && units(prompt) <= 16_000);
        (!config.is_enabled || prompt).then_some(config)
    }
    fn offers(&self, model: &str) -> bool {
        self.is_enabled && !self.unsupported_models.iter().any(|id| id == model)
    }
}

/// The suggestion in a finished answer; `None` inside when the model has none.
fn suggestion(sse: &str) -> Option<Option<String>> {
    let mut completed = None;
    for data in sse.lines().filter_map(|line| line.strip_prefix("data: ")).filter(|data| *data != "[DONE]") {
        let mut event: Value = serde_json::from_str(data).ok()?;
        match event["type"].as_str() {
            Some("error" | "response.failed" | "response.incomplete") => return None,
            Some("response.completed") => completed = Some(event["response"].take()),
            _ => {}
        }
    }
    let completed = completed.filter(|response| response["status"] == "completed")?;
    let output = completed["output"].as_array()?;
    if output.iter().any(|item| item["type"] != "reasoning" && item["type"] != "message") {
        return None;
    }
    let text: String = output
        .iter()
        .filter(|item| item["type"] == "message" && item["role"] == "assistant")
        .flat_map(|item| item["content"].as_array().into_iter().flatten())
        .filter(|part| part["type"] == "output_text")
        .filter_map(|part| part["text"].as_str())
        .collect();
    let answer: Value = serde_json::from_str(&text).ok()?;
    let text = match answer.get("suggestion")? {
        Value::Null => return Some(None),
        Value::String(text) => text,
        _ => return None,
    };
    let control = |c: char| c < ' ' && !matches!(c, '\t' | '\n' | '\r');
    if text.contains(control) {
        return None;
    }
    let text = clean(text);
    Some((!text.is_empty()).then_some(text))
}

type Shared = Arc<OnceCell<Option<String>>>;
/// Everything read for one account; another account starts a new one.
#[derive(Default)]
struct Scope {
    account: String,
    config: tokio::sync::Mutex<Option<(Instant, Arc<Config>)>>,
    /// Oldest first. A caller that leaves hands its request to the next one.
    results: Mutex<Vec<([u8; 32], Instant, Shared)>>,
}
pub(crate) struct Predictions {
    base: String,
    scope: Mutex<Arc<Scope>>,
}
impl Default for Predictions {
    fn default() -> Self {
        Self::at("https://chatgpt.com/backend-api")
    }
}
impl Predictions {
    pub fn at(base: &str) -> Self {
        Self { base: base.into(), scope: Default::default() }
    }
    pub fn clear(&self) {
        *self.scope.lock().expect("prediction scope") = Default::default();
    }
    fn scope(&self, account: &str) -> Arc<Scope> {
        let mut scope = self.scope.lock().expect("prediction scope");
        if scope.account != account {
            *scope = Arc::new(Scope { account: account.into(), ..Default::default() });
        }
        scope.clone()
    }
    fn current(&self, scope: &Arc<Scope>) -> Result<(), Refusal> {
        if Arc::ptr_eq(scope, &self.scope.lock().expect("prediction scope")) { Ok(()) } else { Err(Refusal::Stale) }
    }

    pub(crate) async fn send(request: reqwest::RequestBuilder, access: &Access, wait: u64, limit: usize) -> Result<Vec<u8>, Refusal> {
        let request = request
            .bearer_auth(&access.token)
            .header("chatgpt-account-id", &access.account_id)
            .header("user-agent", USER_AGENT)
            .timeout(Duration::from_secs(wait));
        let mut response = request.send().await.map_err(|_| Refusal::Failed)?;
        if !response.status().is_success() {
            return Err(Refusal::Failed);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| Refusal::Failed)? {
            bytes.extend_from_slice(&chunk);
            if bytes.len() > limit {
                return Err(Refusal::Failed);
            }
        }
        Ok(bytes)
    }
    async fn config(&self, client: &reqwest::Client, access: &Access, scope: &Arc<Scope>) -> Result<Arc<Config>, Refusal> {
        let mut kept = scope.config.lock().await;
        if let Some((at, config)) = kept.as_ref()
            && at.elapsed() < KEPT
        {
            return Ok(config.clone());
        }
        let request = client.get(format!("{}/wham/predictions/config", self.base)).header("accept", "application/json");
        let bytes = Self::send(request, access, 15, 32_000).await?;
        let config = Arc::new(Config::read(&bytes).ok_or(Refusal::Failed)?);
        self.current(scope)?;
        *kept = Some((Instant::now(), config.clone()));
        Ok(config)
    }

    /// Names for the settings row; works while the setting is off.
    pub async fn names(
        &self,
        client: &reqwest::Client,
        access: &Access,
        models: Vec<(String, String)>,
    ) -> Result<Vec<String>, Refusal> {
        if models.is_empty() {
            return Ok(Vec::new());
        }
        let scope = self.scope(&access.account_id);
        let config = self.config(client, access, &scope).await?;
        Ok(models.into_iter().filter(|(id, _)| config.offers(id)).map(|(_, name)| name).take(32).collect())
    }

    /// `Ok(None)`: nothing to suggest, or not offered for this model.
    pub async fn generate(
        &self,
        client: &reqwest::Client,
        access: &Access,
        input: &Input,
        enabled: impl Fn() -> bool,
    ) -> Result<Option<String>, Refusal> {
        let scope = self.scope(&access.account_id);
        let active = || if enabled() { self.current(&scope) } else { Err(Refusal::Stale) };
        let config = self.config(client, access, &scope).await?;
        active()?;
        if !config.offers(&input.model) {
            return Ok(None);
        }
        let key: [u8; 32] = Sha256::digest(json!(input).to_string()).into();
        let shared = {
            let mut results = scope.results.lock().expect("predictions");
            results.retain(|(_, at, _)| at.elapsed() < KEPT);
            match results.iter().find(|row| row.0 == key) {
                Some((_, _, shared)) => shared.clone(),
                None => {
                    if results.len() >= 32 {
                        results.remove(0);
                    }
                    results.push((key, Instant::now(), Shared::default()));
                    results.last().expect("just added").2.clone()
                }
            }
        };
        let ask = || async {
            let metadata = json!({"thread_source":"composer_predictions","turn_trigger":"composer_predictions",
                "model":input.model,"prediction_source_thread_id":input.session_id,
                "prediction_source_turn_id":input.turn_id,"prediction_trigger":"live"})
            .to_string();
            // Header values must stay ASCII; the body keeps the text as it is.
            let header: String = metadata
                .chars()
                .flat_map(|c| if c.is_ascii() { vec![c.to_string()] } else {
                    c.encode_utf16(&mut [0; 2]).iter().map(|unit| format!("\\u{unit:04x}")).collect()
                })
                .collect();
            let request = client
                .post(format!("{}/codex/responses", self.base))
                .header("accept", "text/event-stream")
                .header("x-codex-turn-metadata", header)
                .json(&input.body(&config, &metadata));
            let bytes = Self::send(request, access, 30, 1024 * 1024).await?;
            let found = std::str::from_utf8(&bytes).ok().and_then(suggestion).ok_or(Refusal::Failed)?;
            active()?;
            Ok(found.map(|text| as_typed(&text, &input.typed())))
        };
        let found = shared.get_or_try_init(ask).await?.clone();
        active()?;
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_llm_llm::suggestion::MAX_SUGGESTION_CHARS;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn input() -> Value {
        json!({"sessionId":"session-one","turnId":"turn-one","model":"gpt-6.1-sol",
            "messages":[{"role":"user","text":"修复按钮，先别发布。"},{"role":"assistant","text":"已修复并测试。"}]})
    }
    fn frame(found: Value, extra: &[Value]) -> String {
        let text = json!({"suggestion":found}).to_string();
        let mut output = vec![json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":text}]})];
        output.extend_from_slice(extra);
        format!("data: {}\n\n", json!({"type":"response.completed","response":{"status":"completed","output":output}}))
    }
    fn config(patch: Value) -> Value {
        let mut config = json!({"is_enabled":true,"prompt":"Predict the next user message as JSON.","prediction_reasoning_effort":"high"});
        config.as_object_mut().unwrap().extend(patch.as_object().unwrap().clone());
        config
    }
    /// A service that records each request and gives the settings or an answer.
    async fn service(config: Value, status: u16) -> (Predictions, Arc<Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let calls = Arc::new(Mutex::new(Vec::new()));
        let log = calls.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let (log, config) = (log.clone(), config.to_string());
                tokio::spawn(async move {
                    let mut seen = Vec::new();
                    let mut part = [0; 4096];
                    let whole = |seen: &[u8]| {
                        let text = String::from_utf8_lossy(seen).into_owned();
                        let (head, body) = text.split_once("\r\n\r\n")?;
                        let size = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ")?.parse().ok());
                        (body.len() >= size.unwrap_or(0)).then_some(text)
                    };
                    let text = loop {
                        if let Some(text) = whole(&seen) { break text }
                        let Ok(n @ 1..) = stream.read(&mut part).await else { return };
                        seen.extend_from_slice(&part[..n]);
                    };
                    // Something on the machine may look at any new port.
                    if text.starts_with("GET / ") { return }
                    let settings = text.starts_with("GET /wham/predictions/config");
                    let answer = if text.contains("WHAT IS THIS") { "What about Windows?" } else { "打开预览看看。" };
                    log.lock().unwrap().push(text);
                    let (status, body) = if settings { (200, config) } else { (status, frame(json!(answer), &[])) };
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    let head = format!("HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                    let _ = stream.write_all((head + &body).as_bytes()).await;
                });
            }
        });
        (Predictions::at(&base), calls)
    }
    fn access(account: &str) -> Access {
        Access { id: "slot".into(), account_id: account.into(), token: "fixture".into() }
    }
    async fn ask(service: &Predictions, account: &str, payload: Value) -> Result<Option<String>, Refusal> {
        service.generate(&reqwest::Client::new(), &access(account), &Input::read(&payload)?, || true).await
    }

    // tests/composer-predictions.test.mjs
    #[test]
    fn unfinished_or_oversized_context_is_refused() {
        assert!(Input::read(&input()).is_ok());
        for patch in [
            json!({"model":"invalid model id"}), json!({"sessionId":""}), json!({"turnId":""}),
            json!({"messages":[{"role":"tool","text":"hidden"},{"role":"assistant","text":"a"}]}),
            json!({"messages":[{"role":"user","text":"x".repeat(24_001)},{"role":"assistant","text":"a"}]}),
            json!({"messages":[{"role":"user","text":"x"},{"role":"user","text":"a"}]}),
        ] {
            let mut payload = input();
            payload.as_object_mut().unwrap().extend(patch.as_object().unwrap().clone());
            assert!(Input::read(&payload).is_err(), "{patch}");
        }
    }
    #[test]
    fn only_a_finished_text_answer_is_read() {
        assert_eq!(suggestion(&frame(Value::Null, &[])), Some(None));
        assert_eq!(suggestion(&frame(json!("  好的。  "), &[])), Some(Some("好的。".into())));
        assert_eq!(suggestion(&frame(json!("a".repeat(601)), &[])), Some(None));
        let failed = |event: Value| format!("data: {event}\n");
        for sse in [
            frame(json!("a"), &[json!({"type":"function_call","name":"shell"})]),
            frame(json!("a\u{7}"), &[]),
            failed(json!({"type":"response.failed"})),
            failed(json!({"type":"response.created"})),
            failed(json!({"type":"response.completed","response":{"status":"completed","output":[]}})),
        ] {
            assert_eq!(suggestion(&sse), None, "{sse}");
        }
    }
    #[test]
    fn suggestion_keeps_the_users_voice() {
        for line in [
            "can you check that?",
            "i want to try the other version",
            "should we change the name?",
            "the second one please",
            "yep do that",
            "not this tab, the other tab",
            "why does it say Let me?",
            "这个也能修吗？",
        ] {
            assert_eq!(suggestion(&frame(json!(line), &[])), Some(Some(line.into())));
        }
        for line in [
            "Would you like the other one?",
            "Do you want me to try again?",
            "SHALL I run it?",
            "should i continue?",
            "I can make that change.",
            "I'll check it.",
            "I will find it.",
            " Let me fix it.",
            "Here is the result.",
            "Here’s an example.",
            "Sure, I'll do it.",
        ] {
            assert_eq!(suggestion(&frame(json!(line), &[])), Some(None), "{line}");
        }
    }
    #[test]
    fn a_suggestion_keeps_only_whole_sentences_within_260_characters() {
        let clean = |text: &str| suggestion(&frame(json!(text), &[])).unwrap();
        let limit = "x".repeat(260);
        let long = "x".repeat(261);
        assert_eq!(clean(&limit), Some(limit));
        assert_eq!(clean(&long), None);
        assert_eq!(clean(&format!("try the other one? {long}")), Some("try the other one?".into()));
        assert_eq!(clean(&format!("open main.rs from version 4.1 and {long}")), None);
        assert_eq!(clean(&format!("再试一次！{long}")), Some("再试一次！".into()));
        let unicode = "字🙂".repeat(130);
        assert_eq!(clean(&unicode), Some(unicode.clone()));
        assert_eq!(clean(&format!("{unicode}🙂")), None);
        let complete = format!("{}!", "x".repeat(259));
        assert_eq!(clean(&format!("{complete} {long}")), Some(complete));
        assert_eq!(clean("go ahead with that one"), Some("go ahead with that one".into()));
        assert_eq!(clean("go ahead\nadditional line"), Some("go ahead".into()));
        assert_eq!(clean(&format!("try it? {}", "x".repeat(700))), Some("try it?".into()));
        assert!(INSTRUCTIONS.contains(&format!("{MAX_SUGGESTION_CHARS} characters")));
    }
    #[tokio::test]
    async fn a_suggestion_is_written_the_way_the_person_types() {
        let (service, _) = service(config(json!({})), 200).await;
        let mut payload = input();
        payload["messages"][0]["text"] = json!("WHAT IS THIS");
        assert_eq!(ask(&service, "account-one", payload).await, Ok(Some("WHAT ABOUT WINDOWS".into())));
    }
    #[tokio::test]
    async fn one_turn_is_asked_about_once_without_tools() {
        let (service, calls) = service(config(json!({})), 200).await;
        let (one, two) = tokio::join!(ask(&service, "account-one", input()), ask(&service, "account-one", input()));
        assert_eq!(one, Ok(Some("打开预览看看。".into())));
        assert_eq!(one, two);
        ask(&service, "account-one", input()).await.unwrap();
        let sent = calls.lock().unwrap().clone();
        assert_eq!(sent.len(), 2, "the settings, then one request");
        let body: Value = serde_json::from_str(sent[1].split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!((&body["tools"], &body["tool_choice"], &body["store"]), (&json!([]), &json!("none"), &json!(false)));
        assert_eq!(body["input"], json!([
            {"role":"user","content":[{"type":"input_text","text":"修复按钮，先别发布。"}]},
            {"role":"assistant","content":[{"type":"output_text","text":"已修复并测试。"}]},
            {"role":"user","content":[{"type":"input_text","text":"Predict the next user message as JSON."}]},
        ]));
        assert!(body["instructions"].as_str().unwrap().contains("the way the user types"));
        let metadata: Value = serde_json::from_str(body["client_metadata"]["x-codex-turn-metadata"].as_str().unwrap()).unwrap();
        assert_eq!(metadata["prediction_source_turn_id"], "turn-one");
        assert!(!body.to_string().contains("account-one") && !body.to_string().contains("fixture"));

        ask(&service, "account-two", input()).await.unwrap();
        assert_eq!(calls.lock().unwrap().len(), 4, "another account starts over");
        service.clear();
        ask(&service, "account-two", input()).await.unwrap();
        assert_eq!(calls.lock().unwrap().len(), 6);
    }
    #[tokio::test]
    async fn an_account_or_model_without_the_feature_is_not_asked() {
        for patch in [json!({"is_enabled":false}), json!({"unsupported_models":["gpt-6.1-sol"]})] {
            let (service, calls) = service(config(patch), 200).await;
            assert_eq!(ask(&service, "a", input()).await, Ok(None));
            assert_eq!(calls.lock().unwrap().len(), 1);
        }
        let (service, calls) = service(config(json!({"unsupported_models":["gone"]})), 200).await;
        let models = ["gpt-6.2-sol", "gone"].map(|id| (id.to_owned(), id.to_uppercase()));
        let names = service.names(&reqwest::Client::new(), &access("a"), models.into()).await;
        assert_eq!(names, Ok(vec!["GPT-6.2-SOL".into()]));
        assert_eq!(calls.lock().unwrap().len(), 1);
    }
    #[tokio::test]
    async fn a_failure_is_not_repeated_and_late_answers_are_dropped() {
        let (service, calls) = service(config(json!({})), 500).await;
        assert_eq!(ask(&service, "a", input()).await, Err(Refusal::Failed));
        assert_eq!(calls.lock().unwrap().len(), 2);

        let (service, calls) = self::service(config(json!({})), 200).await;
        let (client, access, read) = (reqwest::Client::new(), access("a"), Input::read(&input()).unwrap());
        let on = AtomicBool::new(true);
        let off = async {
            tokio::time::sleep(Duration::from_millis(5)).await;
            on.store(false, Ordering::Relaxed);
        };
        let (result, ()) = tokio::join!(service.generate(&client, &access, &read, || on.load(Ordering::Relaxed)), off);
        assert_eq!(result, Err(Refusal::Stale));
        assert_eq!(calls.lock().unwrap().len(), 1, "switched off before the request");
    }
}
