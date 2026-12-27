//! `dsh mcp-server <socket>`: the program Claude Code starts to use subagents in
//! the open DSH. It speaks the Model Context Protocol on stdin and stdout and
//! asks the door in `dsh_app_web::webhost::subagent_door` once per tool call, so
//! it holds no subagent itself. Only protocol messages go to stdout.

use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Duration};

use dsh_app_web::backend::subagent_desk::{instructions, tools};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt as _, AsyncWrite, AsyncWriteExt as _, BufReader},
    net::UnixStream,
    sync::mpsc,
    task::JoinHandle,
};

/// Protocol versions this program can speak, the newest first.
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// A caller that shows progress hears from a waiting call this often.
const PROGRESS: Duration = Duration::from_secs(15);

struct Server {
    socket: PathBuf,
    /// The folder its subagents work in.
    folder: String,
    /// The caller's session, the same after it is resumed.
    session: String,
    version: String,
}

pub async fn run(socket: PathBuf, version: String) -> anyhow::Result<()> {
    let folder = std::env::var("CLAUDE_PROJECT_DIR")
        .ok()
        .filter(|folder| !folder.is_empty());
    let folder = match folder {
        Some(folder) => folder,
        None => std::env::current_dir()?.display().to_string(),
    };
    let session = std::env::var("CLAUDE_CODE_SESSION_ID")
        .ok()
        .filter(|session| !session.is_empty());
    let server = Server {
        socket,
        folder,
        session: session.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
        version,
    };
    serve(
        server,
        BufReader::new(tokio::io::stdin()),
        tokio::io::stdout(),
    )
    .await?;
    Ok(())
}

async fn serve(
    server: Server,
    input: impl AsyncBufRead + Unpin,
    mut output: impl AsyncWrite + Unpin,
) -> std::io::Result<()> {
    let server = Arc::new(server);
    let (send, mut outgoing) = mpsc::unbounded_channel::<Value>();
    let mut lines = input.lines();
    let mut calls: HashMap<String, JoinHandle<()>> = HashMap::new();
    let mut caller = String::new();
    loop {
        tokio::select! {
            Some(message) = outgoing.recv() => {
                output.write_all(format!("{message}\n").as_bytes()).await?;
                output.flush().await?;
            }
            line = lines.next_line() => {
                let Some(line) = line? else { break };
                if line.trim().is_empty() {
                    continue;
                }
                let Ok(message) = serde_json::from_str::<Value>(&line) else {
                    let _ = send.send(failed(Value::Null, -32700, "The message is not valid JSON."));
                    continue;
                };
                calls.retain(|_, call| !call.is_finished());
                let (id, params) = (message["id"].clone(), &message["params"]);
                let answer = match message["method"].as_str() {
                    Some("initialize") => {
                        caller = params["clientInfo"]["name"].as_str().unwrap_or_default().to_owned();
                        let asked = params["protocolVersion"].as_str().unwrap_or_default();
                        Ok(json!({
                            "protocolVersion": VERSIONS.iter().find(|version| **version == asked).unwrap_or(&VERSIONS[0]),
                            "capabilities": { "tools": {} },
                            "serverInfo": { "name": "dsh", "title": "DSH", "version": server.version },
                            "instructions": instructions(false),
                        }))
                    }
                    Some("ping") => Ok(json!({})),
                    Some("tools/list") => Ok(json!({ "tools": tools(false) })),
                    Some("tools/call") if !id.is_null() => {
                        let (server, send, params, caller) = (server.clone(), send.clone(), params.clone(), caller.clone());
                        let key = id.to_string();
                        let call = tokio::spawn(async move {
                            let _ = send.send(server.call(id, &params, &caller, &send).await);
                        });
                        calls.insert(key, call);
                        continue;
                    }
                    Some("notifications/cancelled") => {
                        // Ends the wait; the subagents go on in DSH.
                        if let Some(call) = calls.remove(&params["requestId"].to_string()) {
                            call.abort();
                        }
                        continue;
                    }
                    Some(_) => Err("This method is not supported."),
                    None => continue,
                };
                if !id.is_null() {
                    let _ = send.send(match answer {
                        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                        Err(error) => failed(id, -32601, error),
                    });
                }
            }
        }
    }
    // Answers given before the caller closed its end still go out.
    while let Ok(message) = outgoing.try_recv() {
        output.write_all(format!("{message}\n").as_bytes()).await?;
    }
    output.flush().await
}

fn failed(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

impl Server {
    async fn call(
        &self,
        id: Value,
        params: &Value,
        caller: &str,
        send: &mpsc::UnboundedSender<Value>,
    ) -> Value {
        let tool = &params["name"];
        if !tools(false)
            .as_array()
            .is_some_and(|tools| tools.iter().any(|known| known["name"] == *tool))
        {
            return failed(id, -32602, "There is no tool with this name.");
        }
        let request = json!({
            "tool": tool,
            "arguments": params["arguments"],
            "session": self.session,
            "from": caller,
            "folder": self.folder,
        });
        let token = params["_meta"]["progressToken"].clone();
        let asked = self.ask(&request);
        tokio::pin!(asked);
        let mut round = 0;
        let answer = loop {
            tokio::select! {
                answer = &mut asked => break answer,
                () = tokio::time::sleep(PROGRESS), if !token.is_null() => {
                    round += 1;
                    let progress = json!({ "progressToken": token, "progress": round, "message": "Subagents are working in DSH" });
                    let _ = send.send(json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": progress }));
                }
            }
        };
        let (text, error) = match answer {
            Ok(value) => (value.to_string(), false),
            Err(error) => (error, true),
        };
        json!({ "jsonrpc": "2.0", "id": id, "result": { "content": [{ "type": "text", "text": text }], "isError": error } })
    }

    /// One request to the open DSH, and its answer.
    async fn ask(&self, request: &Value) -> Result<Value, String> {
        const CLOSED: &str = "DSH cannot be reached. Ask the user to open DSH and to switch on Settings > Claude Agent > Let Claude Code use subagents in DSH.";
        const LEFT: &str = "DSH was closed before it answered.";
        let mut stream = UnixStream::connect(&self.socket)
            .await
            .map_err(|_| CLOSED)?;
        // SAFETY: getuid has no preconditions.
        let own = unsafe { libc::getuid() };
        if !stream.peer_cred().is_ok_and(|peer| peer.uid() == own) {
            return Err(CLOSED.into());
        }
        stream
            .write_all(format!("{request}\n").as_bytes())
            .await
            .map_err(|_| LEFT)?;
        let mut line = String::new();
        BufReader::new(stream)
            .read_line(&mut line)
            .await
            .map_err(|_| LEFT)?;
        let mut answer: Value = serde_json::from_str(&line).map_err(|_| LEFT)?;
        if answer["ok"] == true {
            return Ok(answer["value"].take());
        }
        Err(answer["error"].as_str().unwrap_or(LEFT).to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{io::DuplexStream, net::UnixListener};

    struct Caller {
        write: DuplexStream,
        read: tokio::io::Lines<BufReader<DuplexStream>>,
        served: JoinHandle<std::io::Result<()>>,
        folder: tempfile::TempDir,
    }

    impl Caller {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let (write, input) = tokio::io::duplex(1 << 16);
            let (output, read) = tokio::io::duplex(1 << 16);
            let server = Server {
                socket: folder.path().join("door"),
                folder: "/here".into(),
                session: "session-1".into(),
                version: "1".into(),
            };
            let served = tokio::spawn(serve(server, BufReader::new(input), output));
            Self {
                write,
                read: BufReader::new(read).lines(),
                served,
                folder,
            }
        }

        async fn say(&mut self, message: Value) {
            self.write
                .write_all(format!("{message}\n").as_bytes())
                .await
                .unwrap();
        }

        async fn hear(&mut self) -> Value {
            serde_json::from_str(&self.read.next_line().await.unwrap().unwrap()).unwrap()
        }

        async fn call(&mut self, id: u64, name: &str, arguments: Value) {
            self.say(json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } })).await;
        }
    }

    #[tokio::test]
    async fn a_caller_learns_the_tools_and_that_dsh_is_closed() {
        let mut caller = Caller::new();
        caller.say(json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-03-26", "clientInfo": { "name": "claude-code" } } })).await;
        assert_eq!(
            caller.hear().await["result"]["protocolVersion"],
            "2025-03-26"
        );
        caller
            .say(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
            .await;
        caller
            .say(json!({ "jsonrpc": "2.0", "id": "a", "method": "tools/list" }))
            .await;
        let listed = caller.hear().await;
        assert_eq!(
            (
                &listed["id"],
                listed["result"]["tools"].as_array().unwrap().len()
            ),
            (&json!("a"), 5)
        );
        caller
            .say(json!({ "jsonrpc": "2.0", "id": 2, "method": "resources/list" }))
            .await;
        assert_eq!(caller.hear().await["error"]["code"], -32601);
        caller.call(3, "check_subagents", json!({})).await;
        let answer = caller.hear().await;
        assert_eq!(answer["result"]["isError"], true);
        assert!(
            answer["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("open DSH")
        );
        drop(caller.write);
        caller.served.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn a_call_is_one_request_and_cancelling_it_only_leaves() {
        let mut caller = Caller::new();
        let door = UnixListener::bind(caller.folder.path().join("door")).unwrap();
        caller
            .call(
                1,
                "start_subagent",
                json!({ "title": "T", "task": "Do it" }),
            )
            .await;
        let (stream, _) = door.accept().await.unwrap();
        let mut stream = BufReader::new(stream);
        let mut line = String::new();
        stream.read_line(&mut line).await.unwrap();
        let request: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(
            (
                &request["tool"],
                &request["folder"],
                &request["session"],
                &request["arguments"]["task"]
            ),
            (
                &json!("start_subagent"),
                &json!("/here"),
                &json!("session-1"),
                &json!("Do it")
            )
        );
        stream
            .write_all(b"{\"ok\":true,\"value\":{\"name\":\"t\"}}\n")
            .await
            .unwrap();
        assert_eq!(
            caller.hear().await["result"]["content"][0]["text"],
            r#"{"name":"t"}"#
        );

        caller
            .call(2, "check_subagents", json!({ "wait_seconds": 600 }))
            .await;
        let (stream, _) = door.accept().await.unwrap();
        let mut stream = BufReader::new(stream);
        line.clear();
        stream.read_line(&mut line).await.unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&line).unwrap()["arguments"]["wait_seconds"],
            600
        );
        caller.say(json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 2 } })).await;
        line.clear();
        assert_eq!(stream.read_line(&mut line).await.unwrap(), 0);
        caller
            .say(json!({ "jsonrpc": "2.0", "id": 3, "method": "ping" }))
            .await;
        assert_eq!(caller.hear().await["id"], 3);
    }
}
