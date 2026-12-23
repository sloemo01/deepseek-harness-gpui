#![cfg(unix)]

use dsh_host::{
    lifecycle::Generation,
    supervisor::{HostLaunch, HostProcess},
};
use std::ffi::OsString;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn status(url: &str, cookie: Option<&str>) -> String {
    let address = url.strip_prefix("http://").unwrap();
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    let cookie = cookie.map_or(String::new(), |cookie| format!("Cookie: {cookie}\r\n"));
    let request = format!(
        "POST /api/missing HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: 2\r\n{cookie}Connection: close\r\n\r\n{{}}"
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    response.lines().next().unwrap_or_default().to_owned()
}

async fn rpc(url: &str, cookie: &str, method: &str, args: serde_json::Value) -> serde_json::Value {
    let address = url.strip_prefix("http://").unwrap();
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    let body = serde_json::json!({
        "type": "client-request",
        "rpcId": "integration-rpc",
        "method": method,
        "payload": { "args": args }
    })
    .to_string();
    let request = format!(
        "POST /api/{method} HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    assert!(
        response.starts_with("HTTP/1.1 200"),
        "unexpected RPC status: {response}"
    );
    let body = response.split("\r\n\r\n").nth(1).unwrap_or_default();
    serde_json::from_str(body).expect("RPC body is JSON")
}

#[tokio::test]
#[ignore = "requires a packaged dsh runtime installation; sparse rust checkouts only carry crates"]
async fn supervised_desktop_host_authenticates_and_stops_gracefully() {
    let root = std::env::temp_dir().join(format!("dsh-desktop-host-test-{}", uuid::Uuid::new_v4()));
    let runtime_dir = root.join("install");
    let project_dir = root.join("project");
    std::fs::create_dir_all(&runtime_dir).unwrap();
    std::fs::write(
        runtime_dir.join("package.json"),
        r#"{"name":"@deepseek-ai/dsh","version":"0.0.0","dependencies":{}}
"#,
    )
    .unwrap();
    std::fs::create_dir_all(root.join("home")).unwrap();
    dsh_host::desktop_runtime::ensure_project_profile(&project_dir).unwrap();
    let launch = HostLaunch {
        program: env!("CARGO_BIN_EXE_dsh").into(),
        args: vec![
            "desktop-host".into(),
            runtime_dir.clone().into_os_string(),
            project_dir.clone().into_os_string(),
        ],
        env: vec![(OsString::from("HOME"), root.join("home").into_os_string())],
        cwd: None,
    };
    let host = HostProcess::spawn(&launch, Generation::FIRST, None).unwrap();
    let ready = tokio::time::timeout(Duration::from_secs(240), host.ready())
        .await
        .unwrap()
        .unwrap();
    assert!(ready.url.starts_with("http://127.0.0.1:"));
    assert!(status(&ready.url, None).await.contains(" 401 "));
    assert!(
        !status(&ready.url, Some(&ready.authentication_cookie))
            .await
            .contains(" 401 ")
    );
    let settings = rpc(
        &ready.url,
        &ready.authentication_cookie,
        "settings/describe",
        serde_json::json!([]),
    )
    .await;
    assert_eq!(settings["rpcId"], "integration-rpc");
    assert_eq!(
        settings["result"]["ok"], true,
        "settings failed: {settings}"
    );
    let sessions = rpc(
        &ready.url,
        &ready.authentication_cookie,
        "session/list",
        serde_json::json!({ "_request": { "limit": 20 } }),
    )
    .await;
    assert_eq!(sessions["rpcId"], "integration-rpc");
    assert_eq!(
        sessions["result"]["ok"], true,
        "session/list failed: {sessions}"
    );

    // Pure routing proof: the unary HTTP response must be a 200 RPC envelope
    // (never a 404), even if the business result errors for the fake agent.
    let commands = rpc(
        &ready.url,
        &ready.authentication_cookie,
        "commands/list",
        serde_json::json!({ "agentId": "routing-probe" }),
    )
    .await;
    assert!(
        commands.get("result").is_some(),
        "commands/list returned no RPC envelope (routing broken): {commands}"
    );

    let created_session = rpc(
        &ready.url,
        &ready.authentication_cookie,
        "session/create",
        serde_json::json!({ "request": {} }),
    )
    .await;
    assert_eq!(
        created_session["result"]["ok"], true,
        "session/create failed: {created_session}"
    );
    let session_id = created_session["result"]["value"]["sessionId"]
        .as_str()
        .expect("session/create returns a sessionId")
        .to_owned();
    let session_id = session_id.as_str();
    let terminal_id = "desktop-host-terminal-integration";
    let shells = rpc(
        &ready.url,
        &ready.authentication_cookie,
        "terminal/shells",
        serde_json::json!({ "agentId": session_id }),
    )
    .await;
    assert_eq!(
        shells["result"]["ok"], true,
        "terminal/shells failed: {shells}"
    );
    let shell_path = shells["result"]["value"]
        .as_array()
        .and_then(|shells| shells.first())
        .and_then(|shell| shell["path"].as_str())
        .expect("terminal/shells returns a shell path")
        .to_owned();
    let created = rpc(
        &ready.url,
        &ready.authentication_cookie,
        "terminal/create",
        serde_json::json!({
            "agentId": session_id,
            "request": {
                "shellPath": shell_path,
                "id": terminal_id,
                "cols": 80,
                "rows": 24
            }
        }),
    )
    .await;
    assert_eq!(
        created["result"]["ok"], true,
        "terminal/create failed: {created}"
    );
    let listed = rpc(
        &ready.url,
        &ready.authentication_cookie,
        "terminal/list",
        serde_json::json!({ "sessionId": session_id }),
    )
    .await;
    assert!(
        listed["result"]["value"]
            .as_array()
            .is_some_and(|terminals| terminals
                .iter()
                .any(|terminal| terminal["id"] == terminal_id)),
        "terminal/list omitted the created terminal: {listed}"
    );
    let closed = rpc(
        &ready.url,
        &ready.authentication_cookie,
        "terminal/close",
        serde_json::json!({ "agentId": session_id, "id": terminal_id }),
    )
    .await;
    assert_eq!(
        closed["result"]["ok"], true,
        "terminal/close failed: {closed}"
    );

    let agents = rpc(
        &ready.url,
        &ready.authentication_cookie,
        "agentPresets/list",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(
        agents["result"]["ok"], true,
        "agentPresets/list failed: {agents}"
    );
    let agent_ids = agents["result"]["value"]["presets"]
        .as_array()
        .expect("agent preset rows")
        .iter()
        .map(|row| row["id"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(agent_ids, ["standard", "ptc", "minimal", "cordis"]);
    assert_eq!(agents["result"]["value"]["presets"][0]["isDefault"], true);
    // The original page takes any `broken` value, null too, as the reason a
    // preset cannot be used.
    for row in agents["result"]["value"]["presets"].as_array().unwrap() {
        assert!(row.get("broken").is_none(), "healthy preset: {row}");
    }
    let catalog = rpc(
        &ready.url,
        &ready.authentication_cookie,
        "permissionPresets/catalog",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(
        catalog["result"]["ok"], true,
        "permissionPresets/catalog failed: {catalog}"
    );
    let permission_ids = catalog["result"]["value"]["options"]
        .as_array()
        .expect("permission preset rows")
        .iter()
        .map(|row| row["value"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(
        permission_ids,
        ["read-only", "workspace-write", "danger-full-access"]
    );
    assert_eq!(
        catalog["result"]["value"]["defaultPreset"],
        "workspace-write"
    );
    let inspection = host.inspect_quit().await.unwrap();
    assert!(!inspection.active_tasks && !inspection.scheduled_tasks);
    host.stop(true).await.unwrap();
    assert!(host.inspect_quit().await.is_err());
}

async fn rpc_raw(url: &str, cookie: &str, method: &str, args: serde_json::Value) -> String {
    let address = url.strip_prefix("http://").unwrap();
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    let body = serde_json::json!({
        "type": "client-request",
        "rpcId": "integration-rpc",
        "method": method,
        "payload": { "args": args }
    })
    .to_string();
    let request = format!(
        "POST /api/{method} HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    // A Host that exits mid-request resets the connection; the request has
    // settled either way.
    let _ = stream.read_to_string(&mut response).await;
    response
}

#[tokio::test]
#[ignore = "requires a built dsh source checkout as the runtime; sparse rust checkouts only carry crates"]
async fn a_profile_that_fails_to_boot_after_ready_settles_requests_and_reports_the_failure() {
    let root = std::env::temp_dir().join(format!("dsh-desktop-host-test-{}", uuid::Uuid::new_v4()));
    let runtime_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let project_dir = root.join("project");
    std::fs::create_dir_all(root.join("home")).unwrap();
    dsh_host::desktop_runtime::ensure_project_profile(&project_dir).unwrap();
    std::fs::write(project_dir.join("cordis.patch.yml"), "[ unclosed\n").unwrap();
    let launch = HostLaunch {
        program: env!("CARGO_BIN_EXE_dsh").into(),
        args: vec![
            "desktop-host".into(),
            runtime_dir.clone().into_os_string(),
            project_dir.clone().into_os_string(),
        ],
        env: vec![(OsString::from("HOME"), root.join("home").into_os_string())],
        cwd: None,
    };
    let (failed, mut failure) = tokio::sync::mpsc::unbounded_channel();
    let sink: dsh_host::supervisor::FailureSink = std::sync::Arc::new(move |_, error| {
        let _ = failed.send(error);
    });
    let host = HostProcess::spawn(&launch, Generation::FIRST, Some(sink)).unwrap();
    // The listener is announced before the profile composes.
    let ready = tokio::time::timeout(Duration::from_secs(300), host.ready())
        .await
        .unwrap()
        .unwrap();
    // A request the early surface cannot answer waits for the boot, then
    // settles instead of hanging once the boot fails.
    let listed = tokio::time::timeout(
        Duration::from_secs(300),
        rpc_raw(&ready.url, &ready.authentication_cookie, "session/list", serde_json::json!({})),
    )
    .await
    .expect("session/list settles after a failed boot");
    assert!(!listed.contains("\"ok\":true"), "unexpected success: {listed}");
    let error = tokio::time::timeout(Duration::from_secs(300), failure.recv())
        .await
        .expect("the failure is reported")
        .expect("failure sink open");
    assert!(
        !matches!(error, dsh_host::supervisor::HostFailure::Exited { code: Some(0), .. }),
        "the Host exited successfully: {error}"
    );
    let _ = std::fs::remove_dir_all(root);
}
