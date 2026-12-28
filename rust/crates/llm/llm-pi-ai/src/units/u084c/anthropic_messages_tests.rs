//! The cases were recorded from rc.4's own packages, which sent them to a
//! server on the same machine: what they put on the wire and what they yielded.

use std::io::{Read, Write};

use super::*;
use crate::units::u084a::adapter::PiAiRuntime;
use crate::units::u084c::openai_completions::NativeOpenAiPiAiRuntime;
use crate::units::u084c::pi::PiContext;

fn cases() -> Value {
    serde_json::from_str(include_str!("anthropic_messages_cases.json")).unwrap()
}

/// A long text is recorded as `[part, count]`.
fn unfold(text: &mut Value) {
    if let (Some(part), Some(count)) = (text[0].as_str(), text[1].as_u64()) {
        *text = part.repeat(count as usize).into();
    }
}

/// Serve one answer in two pieces and give back the request.
fn serve(status: u64, body: String) -> (String, std::thread::JoinHandle<String>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let served = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut buffer = [0; 4096];
        loop {
            let read = socket.read(&mut buffer).unwrap();
            request.extend_from_slice(&buffer[..read]);
            let text = String::from_utf8_lossy(&request);
            if read == 0
                || text.split_once("\r\n\r\n").is_some_and(|(_, body)| serde_json::from_str::<Value>(body).is_ok())
            {
                break;
            }
        }
        let (first, second) = body.as_bytes().split_at(body.len() / 2);
        let head = format!("HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
        for part in [head.as_bytes(), first, second] {
            socket.write_all(part).unwrap();
            socket.flush().unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
        String::from_utf8(request).unwrap()
    });
    (url, served)
}

fn model(base_url: &str) -> PiAiModel {
    serde_json::from_value(json!({
        "id":"m","name":"M","api":API,"provider":"p","baseUrl":base_url,"input":["text"],
        "contextWindow":200_000,"maxTokens":8000
    }))
    .unwrap()
}

fn hello() -> PrefixBoundContext {
    let messages = vec![PiMessage::User { content: "hi".into(), timestamp: 0.0 }];
    PrefixBoundContext {
        context: PiContext { system_prompt: None, messages, tools: None },
        digest: Some("digest".into()),
    }
}

/// Sign-ins as they are found with these environment variables and nothing stored.
fn with_environment(values: &[(&str, &str)]) -> crate::units::u084c::auth::PiAiAuthResolver {
    use crate::units::u084a::auth::{PiAiAuthContext, PiAiCredentialStore};
    use dsh_util_launch_environment::units::u078a::{
        LaunchEnvironmentLayerInput, LaunchEnvironmentSource, create_launch_environment_snapshot,
    };
    let environment = create_launch_environment_snapshot(&[LaunchEnvironmentLayerInput {
        source: LaunchEnvironmentSource::Process,
        path: None,
        values: values.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect(),
    }]);
    crate::units::u084c::auth::PiAiAuthResolver::new(PiAiCredentialStore::new(None), PiAiAuthContext::new(None, environment))
}

fn keyed() -> PiAiStreamOptions {
    PiAiStreamOptions { api_key: Some("test".into()), ..Default::default() }
}

async fn ask(model: PiAiModel, options: PiAiStreamOptions) -> Vec<Value> {
    let stream = NativeOpenAiPiAiRuntime::default().stream_simple(model, hello(), options).await.unwrap();
    stream.map(|chunk| serde_json::to_value(chunk).unwrap()).collect().await
}

#[test]
fn requests_are_the_original_ones() {
    for mut case in cases()["requests"].as_array().unwrap().clone() {
        let name = case["name"].as_str().unwrap().to_owned();
        unfold(&mut case["context"]["systemPrompt"]);
        if case["body"].get("system").is_some() {
            unfold(&mut case["body"]["system"][0]["text"]);
        }
        if case["context"]["systemPrompt"].is_null() {
            case["context"].as_object_mut().unwrap().remove("systemPrompt");
        }
        let model: PiAiModel = serde_json::from_value(case["model"].take()).unwrap();
        let context = serde_json::from_value(case["context"].take()).unwrap();
        let options: PiAiStreamOptions = serde_json::from_value(case["options"].take()).unwrap();
        let request = anthropic_request(&model, &PrefixBoundContext { context, digest: None }, &options);
        assert_eq!(request.body, case["body"], "{name}");
        let headers = request_headers(&model, &options, &request.betas, "agent").unwrap();
        let sent: Map<_, _> = headers
            .iter()
            .filter(|(key, _)| *key != "user-agent")
            .map(|(key, value)| (key.to_string(), value.to_str().unwrap().into()))
            .collect();
        assert_eq!(Value::Object(sent), case["headers"], "{name}");
    }
}

#[tokio::test]
async fn replies_become_the_original_chunks() {
    for case in cases()["replies"].as_array().unwrap() {
        let (url, served) = serve(case["status"].as_u64().unwrap(), case["body"].as_str().unwrap().to_owned());
        let chunks = ask(model(&url), keyed()).await;
        let request = served.join().unwrap();
        assert!(request.starts_with("POST /v1/messages?beta=true HTTP/1.1\r\n"), "{request}");
        let mut expected = case["chunks"].as_array().unwrap().clone();
        // A stream here cannot throw, and DSH uses its older code for this on
        // every route.
        if let Some(thrown) = expected.last().and_then(|last| last.get("thrown")).cloned() {
            let failure = json!({"message":thrown["message"],"code":"MALFORMED_RESPONSE"});
            *expected.last_mut().unwrap() = json!({"type":"finish","reason":{"kind":"error","failure":failure}});
        }
        assert_eq!(Value::Array(chunks), Value::Array(expected), "{}", case["name"]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_silent_or_cancelled_reply_ends_once() {
    let hang = || {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let held = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let _ = socket.read(&mut [0; 4096]);
            socket.write_all(b"HTTP/1.1 200 OK\r\n\r\nevent: ping\ndata: {}\n\n").unwrap();
            let _ = socket.read_to_end(&mut Vec::new());
        });
        (url, held)
    };
    let failure = |chunks: &[Value]| {
        assert_eq!(chunks.iter().filter(|chunk| chunk["type"] == "finish").count(), 1, "{chunks:?}");
        let reason = &chunks.last().unwrap()["reason"];
        (reason["kind"].as_str().unwrap().to_owned(), reason["failure"]["code"].as_str().unwrap().to_owned())
    };
    let (url, held) = hang();
    let chunks = ask(model(&url), PiAiStreamOptions { stream_idle_timeout_ms: 50.0, ..keyed() }).await;
    assert_eq!(failure(&chunks), ("error".into(), "TIMEOUT".into()));
    held.join().unwrap();

    let (url, held) = hang();
    let signal = CancellationToken::new();
    let cancel = signal.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        cancel.cancel();
    });
    let chunks = ask(model(&url), PiAiStreamOptions { signal: Some(signal), ..keyed() }).await;
    assert_eq!(failure(&chunks), ("aborted".into(), "ABORTED".into()));
    held.join().unwrap();
}

#[tokio::test]
async fn sign_in_tokens_and_missing_keys_are_refused() {
    let refused = |provider: &str, key: Option<&str>| {
        let mut model = model("http://127.0.0.1:9");
        model.provider = provider.to_owned();
        let options = PiAiStreamOptions { api_key: key.map(str::to_owned), ..Default::default() };
        async move {
            let runtime = NativeOpenAiPiAiRuntime::default();
            runtime.stream_simple(model, hello(), options).await.err().map(|error| error.failure.code)
        }
    };
    assert_eq!(refused("p", Some("sk-ant-oat01-x")).await.as_deref(), Some("UNSUPPORTED_PROTOCOL"));
    let headers = [("Authorization".to_owned(), "Bearer sk-ant-oat01-x".to_owned())].into();
    let options = PiAiStreamOptions { headers: Some(headers), ..keyed() };
    let error = NativeOpenAiPiAiRuntime::default().stream_simple(model("http://127.0.0.1:9"), hello(), options).await.err();
    assert_eq!(error.map(|error| error.failure.code).as_deref(), Some("UNSUPPORTED_PROTOCOL"));
    for name in ["ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_OAUTH_TOKEN"] {
        let mut model = model("http://127.0.0.1:9");
        model.provider = "anthropic".into();
        let runtime = NativeOpenAiPiAiRuntime::with_auth(with_environment(&[(name, "sk-ant-oat01-x")]));
        let error = runtime.stream_simple(model, hello(), PiAiStreamOptions::default()).await.err();
        assert_eq!(error.map(|error| error.failure.code).as_deref(), Some("UNSUPPORTED_PROTOCOL"), "{name}");
        let both = with_environment(&[(name, "sk-ant-oat01-x"), ("ANTHROPIC_API_KEY", "test")]);
        let mut model = self::model("http://127.0.0.1:9");
        model.provider = "anthropic".into();
        let found = both.resolve(&model, None, None).await.unwrap().unwrap();
        assert_eq!(found.api_key.as_deref(), Some("test"), "{name}");
    }
    assert_eq!(refused("github-copilot", Some("x")).await.as_deref(), Some("UNSUPPORTED_PROTOCOL"));
    assert_eq!(refused("p", None).await.as_deref(), Some("MISSING_CREDENTIAL"));
}
