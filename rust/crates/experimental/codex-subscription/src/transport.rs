//! SSE, or a chat's own connection when the user chose WebSocket (`sockets.rs`).
//! oauth-network.js:25,141–148; pi-ai-runtime.js:463; retry-policy.js:1–12.
//! The host owns backoff; `failure.rs` decides what it may send again.
use crate::{
    accounts::Access,
    events::{EventError, Events},
    failure::{Failure, Kind},
    locale::text,
};
use crate::sockets::{Lease, error_code};
use dsh_llm_llm::units::{
    u085b::types::StreamChunk,
    u085c::{error::LlmError, runtime::LlmStream},
};
use eventsource_stream::{EventStreamError, Eventsource};
use futures::StreamExt;
use serde_json::Value;
use std::{sync::LazyLock, time::Duration};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

/// The client pi-ai names, as Node reports it: `pi (darwin 27.0.0; arm64)`.
pub(crate) static USER_AGENT: LazyLock<String> = LazyLock::new(|| {
    let platform = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        os => os,
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        arch => arch,
    };
    let release = std::process::Command::new("uname")
        .arg("-r")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|release| release.trim().to_owned())
        .filter(|release| release.bytes().all(|b| b.is_ascii_graphic()))
        .unwrap_or_default();
    format!("pi ({platform} {release}; {arch})")
});
pub(crate) fn error(lang: &str, key: &str, code: &str) -> LlmError {
    LlmError::new(text(lang, key), code)
}
pub(crate) struct Call {
    pub client: reqwest::Client,
    pub access: Access,
    pub body: Value,
    pub session: Option<String>,
    pub signal: CancellationToken,
    pub lang: String,
    pub idle_minutes: u64,
    pub socket: Option<Lease>,
}
impl Call {
    pub fn stream(self) -> LlmStream {
        Box::pin(async_stream::try_stream! {
            let Self{client,access,body,session,signal,lang,idle_minutes,mut socket}=self;
            let idle=Duration::from_secs(match idle_minutes {2|5|10|20|30=>idle_minutes,_=>10}*60);
            let refused=|e:EventError| match e {
                EventError::Invalid=>LlmError::new("Invalid Codex response","CODEX_RESPONSE"),
                EventError::Failed(mut failure)=>{
                    if failure.kind==Kind::Empty {
                        failure.message=Some(format!("model \"{}\" returned a completed response with no content",body["model"].as_str().unwrap_or_default()));
                    }
                    failure.into_error(&lang)
                }
            };
            // pi-ai openai-codex-responses.js:200-262. Until the first event a
            // broken connection falls back to SSE; after it the turn fails and
            // the host decides. Each way to try again is used once.
            let (mut retry_kept,mut retry_lost,mut retry_full)=(true,true,true);
            'socket: while let Some(lease)=&mut socket {
                let opened=tokio::select! {
                    biased;
                    _=signal.cancelled()=>Err(error(&lang,"runtimeFailed","ABORTED")),
                    live=lease.open(&access)=>Ok(live),
                }?;
                let Some(mut live)=opened else {lease.failed(); lease.fell_back(); break};
                let Some(message)=live.message(&body) else {lease.keep(live); lease.fell_back(); break};
                lease.sent(&message);
                let mut open=live.send(message).await;
                let mut events=Events::default();
                let (mut started,mut silent)=(false,false);
                let (mut blocks,mut replay)=(Vec::new(),None);
                while open {
                    let next=tokio::select! {
                        biased;
                        _=signal.cancelled()=>Err(error(&lang,"runtimeFailed","ABORTED")),
                        next=timeout(idle,live.next())=>Ok(next),
                    }?;
                    let Ok(Some(event))=next else {silent=next.is_err(); open=false; continue};
                    if !started {
                        let retry=match error_code(&event).as_deref() {
                            Some("previous_response_not_found")=>std::mem::take(&mut retry_lost),
                            Some("websocket_connection_limit_reached")=>{
                                if !std::mem::take(&mut retry_full) {open=false; continue;}
                                true
                            }
                            _=>false,
                        };
                        if retry {continue 'socket;}
                    }
                    started=true;
                    for chunk in events.push(&event).map_err(refused)? {
                        match &chunk {
                            StreamChunk::BlockEnd{index,block}=>blocks.push((*index,block.clone())),
                            StreamChunk::Finish{replay_state,..}=>replay=replay_state.clone(),
                            _=>{}
                        }
                        yield chunk;
                    }
                    if events.finished() {
                        blocks.sort_by(|a,b|a.0.total_cmp(&b.0));
                        let id=replay.as_ref().and_then(|r|r.response["responseId"].as_str()).map(str::to_owned);
                        let items=crate::request::answer(
                            body["model"].as_str().unwrap_or_default(),
                            blocks.into_iter().map(|(_,block)|block).collect(),
                            serde_json::to_value(replay).unwrap_or_default(),
                        );
                        if let Some(lease)=socket.take() {lease.done(live,body.clone(),id,items);}
                        return;
                    }
                }
                // The service may have closed a kept connection in the meantime.
                if !started&&live.reused&&std::mem::take(&mut retry_kept) {continue;}
                lease.failed();
                if started {
                    let failure=if silent {Failure::silent(idle)} else {Failure::network(None)};
                    Err(failure.into_error(&lang))?;
                }
                lease.fell_back();
                break;
            }
            // SDK dist/api/openai-codex-responses.js:1297–1308. Never follow redirects.
            let mut request=client.post("https://chatgpt.com/backend-api/codex/responses")
                .bearer_auth(&access.token).header("chatgpt-account-id",&access.account_id)
                .header("originator","pi").header("user-agent",USER_AGENT.as_str()).header("OpenAI-Beta","responses=experimental")
                .header("accept","text/event-stream").json(&body);
            if let Some(id)=session.as_deref().filter(|s|!s.is_empty()).map(crate::request::session_key) {
                request=request.header("session-id",id).header("x-client-request-id",id);
            }
            let cancelled=||error(&lang,"runtimeFailed","ABORTED");
            let mut response=tokio::select! {
                biased;
                _=signal.cancelled()=>Err(cancelled()),
                res=timeout(idle,request.send())=>match res {
                    Ok(Ok(r))=>Ok(r),
                    Ok(Err(e)) if e.is_builder()=>Err(error(&lang,"runtimeFailed","CODEX_REQUEST")),
                    Ok(Err(e)) if e.is_timeout()=>Err(Failure::from(Kind::Timeout).into_error(&lang)),
                    Ok(Err(e))=>Err(Failure::network(Some(&e)).into_error(&lang)),
                    Err(_)=>Err(Failure::silent(idle).into_error(&lang)),
                }
            }?;
            if !response.status().is_success() {
                let mut bytes=Vec::new();
                let collect=async {
                    while let Ok(Some(chunk))=response.chunk().await {
                        if bytes.len()+chunk.len()>64*1024 { break; }
                        bytes.extend_from_slice(&chunk);
                    }
                };
                tokio::select! {
                    _=signal.cancelled()=>Err(cancelled()),
                    _=timeout(idle,collect)=>Ok(()),
                }?;
                let now=chrono::Utc::now().timestamp_millis();
                Err(Failure::http(response.status().as_u16(),response.headers(),&bytes,now).into_error(&lang))?;
            }
            let mut stream=response.bytes_stream().eventsource();
            let mut events=Events::default();
            while !events.finished() {
                let frame=tokio::select! {
                    biased;
                    _=signal.cancelled()=>Err(cancelled()),
                    next=timeout(idle,stream.next())=>match next {
                        Ok(Some(Ok(frame)))=>Ok(frame),
                        Err(_)=>Err(Failure::silent(idle).into_error(&lang)),
                        Ok(Some(Err(EventStreamError::Transport(e))))=>Err(Failure::network(Some(&e)).into_error(&lang)),
                        Ok(_)=>Err(Failure::network(None).into_error(&lang)),
                    }
                }?;
                let chunks=events.push(&frame.data).map_err(refused)?;
                for chunk in chunks {yield chunk;}
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sockets::{Sockets, tests::service};
    use serde_json::json;
    use std::sync::Arc;

    fn answer(id: &str) -> Vec<Value> {
        let item = json!({"type":"message","id":format!("msg_{id}"),"role":"assistant","status":"completed",
            "content":[{"type":"output_text","text":id,"annotations":[]}]});
        vec![
            json!({"type":"response.created","response":{"id":id}}),
            json!({"type":"response.output_item.done","output_index":0,"item":item}),
            json!({"type":"response.completed","response":{"id":id,"status":"completed"}}),
        ]
    }
    fn user(text: &str) -> Value {
        json!({"role":"user","content":[{"type":"input_text","text":text}]})
    }
    async fn ask(sockets: &Arc<Sockets>, input: &[Value]) -> Result<Vec<StreamChunk>, LlmError> {
        let call = Call {
            client: reqwest::Client::new(),
            access: Access { id: "slot".into(), account_id: "account".into(), token: "fixture".into() },
            body: json!({"model":"gpt-6-sol","input":input}),
            session: Some("chat".into()),
            signal: CancellationToken::new(),
            lang: "en".into(),
            idle_minutes: 10,
            socket: Some(sockets.lease("chat", "account").expect("connections are allowed")),
        };
        call.stream().collect::<Vec<_>>().await.into_iter().collect()
    }

    // pi-ai openai-codex-responses.js:1136-1240
    #[tokio::test]
    async fn a_chat_sends_only_what_is_new() {
        let lost = json!({"type":"error","error":{"code":"previous_response_not_found","message":"gone"}});
        let (sockets, seen) =
            service(vec![answer("one"), answer("two"), vec![], answer("three"), vec![lost], answer("four")]).await;
        let mut input = vec![user("first")];
        for (id, next) in [("one", "second"), ("two", "third"), ("three", "fourth"), ("four", "")] {
            let chunks = ask(&sockets, &input).await.unwrap();
            assert!(matches!(chunks.last(), Some(StreamChunk::Finish { .. })));
            input.push(json!({"type":"message","id":format!("msg_{id}"),"role":"assistant","status":"completed",
                "content":[{"type":"output_text","text":id,"annotations":[]}]}));
            input.push(user(next));
        }
        let counts = json!(sockets.counts());
        assert_eq!((&counts["requests"], &counts["deltaRequests"], &counts["sseFallbacks"]), (&json!(6), &json!(3), &json!(0)));
        let seen: Vec<_> = seen
            .lock()
            .unwrap()
            .iter()
            .map(|(connection, body)| {
                let previous = body["previous_response_id"].as_str().unwrap_or_default().to_owned();
                (*connection, previous, body["input"].as_array().unwrap().len())
            })
            .collect();
        let row = |connection, previous: &str, items| (connection, previous.to_owned(), items);
        assert_eq!(
            seen,
            [
                row(0, "", 1),
                row(0, "one", 1),
                // Closed while idle, then everything again on a new connection.
                row(0, "two", 1),
                row(1, "", 5),
                // The service forgot the last answer.
                row(1, "three", 1),
                row(2, "", 7),
            ]
        );
    }

    #[tokio::test]
    async fn a_break_after_the_first_event_fails_the_turn() {
        let (sockets, _) = service(vec![vec![answer("one").remove(0)], vec![]]).await;
        // The service goes silent after one event; its next message never comes.
        let failed = tokio::time::timeout(Duration::from_millis(200), ask(&sockets, &[user("first")])).await;
        assert!(failed.is_err());
        assert!(sockets.lease("chat", "account").is_some(), "a cancelled request is not a failure");
        let error = json!({"type":"error","error":{"code":"rate_limit_exceeded","message":"Rate limit reached"}});
        let (sockets, seen) = service(vec![vec![answer("one").remove(0), error]]).await;
        let failed = ask(&sockets, &[user("first")]).await.unwrap_err();
        assert_eq!(failed.code(), "RATE_LIMIT");
        assert_eq!(seen.lock().unwrap().len(), 1, "the service's own refusal is not sent again");
        assert!(sockets.lease("chat", "account").is_some());
    }
}
