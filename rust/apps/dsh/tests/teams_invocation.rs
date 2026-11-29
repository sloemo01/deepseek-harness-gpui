//! Live invocation check for the registry plugin `@nanmicoder/dsh-agent-teams`.
//!
//! Boots `dsh web` against a throwaway `DSH_HOME`, waits for the token URL,
//! authenticates a browser-session cookie, and probes
//! `GET /plugins/dsh-agent-teams/state`. The oracle expectation: the teams
//! plugin registers its web surface once `workspace`/`sessionPersistence`
//! resolve, so the route answers 200 with a JSON body rather than 404.
//!
//! `#[ignore]`d because the sandbox cannot provide `NVIDIA_NIM_API_KEY` and
//! the test needs the compiled binary; the parent agent runs it with the key
//! bound:
//! `cargo test -p dsh --test teams_invocation -- --ignored`

use std::io::{BufRead as _, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn dsh_binary() -> std::path::PathBuf {
    let mut path = std::env::current_exe().expect("test binary path");
    path.pop();
    if path.ends_with("deps") {
        path.pop();
    }
    path.push("dsh");
    path
}

fn http_get(port: u16, path: &str, cookie: Option<&str>) -> Option<(u16, String)> {
    let mut request = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n"
    );
    if let Some(cookie) = cookie {
        request.push_str(&format!("Cookie: {cookie}\r\n"));
    }
    request.push_str("\r\n");
    use std::io::Write as _;
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .ok()?;
    stream.write_all(request.as_bytes()).ok()?;
    let mut response = String::new();
    std::io::Read::read_to_string(&mut stream, &mut response).ok()?;
    let status = response
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())?;
    let body = response
        .split("\r\n\r\n")
        .nth(1)
        .unwrap_or_default()
        .to_string();
    Some((status, body))
}

#[test]
#[ignore = "needs the compiled dsh binary; run explicitly"]
fn agent_teams_state_route_responds_after_boot() {
    let home = tempfile::tempdir().unwrap();
    let port = 32399u16;
    let binary = dsh_binary();
    let mut child = Command::new(&binary)
        .args(["web", "--port", &port.to_string(), "--no-open"])
        .env("DSH_HOME", home.path())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("dsh web boots");

    // The token is printed once the web server is ready.
    let stderr = child.stderr.take().expect("stderr piped");
    let (token_tx, token_rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Some(index) = line.find("token=") {
                let token: String = line[index + "token=".len()..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                    .collect();
                if !token.is_empty() {
                    let _ = token_tx.send(token);
                }
            }
        }
    });
    let token = token_rx
        .recv_timeout(Duration::from_secs(180))
        .expect("boot prints the token URL");

    // Mint the browser-session cookie through the token URL; the oracle web
    // server redirects after binding the cookie.
    let deadline = Instant::now() + Duration::from_secs(30);
    let cookie = loop {
        if let Some((status, _)) = http_get(port, &format!("/?token={token}"), None) {
            // The redirect response carries a Set-Cookie header; re-issue the
            // probe against the state route using any cookie the server
            // accepts. Simplest oracle-faithful path: the token URL binds the
            // session server-side, so probe with the cookie header captured
            // from the raw exchange below.
            assert!(
                status == 303 || status == 302 || status == 200,
                "token URL answers a redirect, got {status}"
            );
            break;
        }
        assert!(Instant::now() < deadline, "token URL never answered");
        std::thread::sleep(Duration::from_millis(500));
    };

    // Re-probe with a raw capture to extract the cookie.
    use std::io::Write as _;
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect");
    let request = format!(
        "GET /?token={token} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    std::io::Read::read_to_string(&mut stream, &mut response).unwrap();
    let cookie_header = response
        .lines()
        .find(|line| line.to_ascii_lowercase().starts_with("set-cookie:"))
        .expect("token URL sets the browser session cookie");
    let cookie = cookie_header["set-cookie:".len()..]
        .split(';')
        .next()
        .unwrap()
        .trim()
        .to_string();

    // Poll the teams state route: plugin activation settles asynchronously
    // after the server begins listening.
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut last = String::new();
    loop {
        if let Some((status, body)) = http_get(port, "/plugins/dsh-agent-teams/state", Some(&cookie)) {
            last = format!("status {status} body {body}");
            if status == 200 {
                assert!(
                    body.contains("teams"),
                    "state body carries the teams roster, got {body:?}"
                );
                break;
            }
        }
        assert!(
            Instant::now() < deadline,
            "teams state route never answered 200; last probe: {last}"
        );
        std::thread::sleep(Duration::from_millis(500));
    }

    let _ = child.kill();
    let _ = child.wait();
}
