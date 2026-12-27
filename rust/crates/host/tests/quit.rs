//! Quitting while a plugin's web route still has a request open.
#![cfg(feature = "server")]

use dsh_host::{
    HostOptions, HostState, serve_until,
    shutdown::{Exit, HTTP_DRAIN_GRACE, PROCESS_SHUTDOWN_TIMEOUT, Trigger, drain_http, shutdown},
};
use dsh_host_webserver::units::u007c::{
    WebAuthPolicy, WebAuthenticationRule, WebBodyStream, WebCompression, WebResourceRoute, WebResponse,
    WebRouteKind, WebServer, WebServerConfig, WebUpgradeSocketCommand, resource,
};
use std::{
    future::pending,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{Notify, oneshot},
};

/// What the route at `/hold` does with its request.
#[derive(Clone, Copy, PartialEq)]
enum Hold {
    /// Answers this long after the quit.
    AnswersAfter(Duration),
    /// Never answers, as a long poll.
    Never,
    /// Has written the first event of a stream.
    Streams,
}

/// Opens `/hold`, quits while it is open, and says how the Host ended, how long
/// that took and what the client got.
async fn quit_with_open_request(hold: Hold) -> (Exit, Duration, String) {
    let server = WebServer::new(WebServerConfig {
        host: "127.0.0.1".into(),
        port: 0,
        tls: None,
        compression: WebCompression::None,
        compression_level: 1,
        compression_threshold_bytes: 1024,
    })
    .unwrap();
    let (opened, quitting) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let (entered, quit) = (opened.clone(), quitting.clone());
    let (writer, pieces) = tokio::sync::mpsc::channel(1);
    writer.send(WebUpgradeSocketCommand::Write(b"data: first\n\n".to_vec())).await.unwrap();
    let stream = WebBodyStream::new(pieces, |_| {});
    let _seat = server
        .register(WebResourceRoute {
            kind: WebRouteKind::Exact,
            path: "/hold".into(),
            resource: resource(move |_, _| {
                let (entered, quit, stream) = (entered.clone(), quit.clone(), stream.clone());
                async move {
                    if hold == Hold::Streams {
                        return WebResponse { body_stream: Some(stream), ..WebResponse::new(200, Vec::new()) };
                    }
                    entered.notify_one();
                    let Hold::AnswersAfter(after) = hold else {
                        return pending().await;
                    };
                    quit.notified().await;
                    tokio::time::sleep(after).await;
                    WebResponse::new(200, b"answered".to_vec())
                }
            }),
            auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous),
        })
        .unwrap();
    let state = Arc::new(HostState::default().with_webserver(server));
    let (stop, stopped) = oneshot::channel::<()>();
    let host = tokio::spawn(serve_until(
        HostOptions::desktop(),
        state.clone(),
        async move {
            let _ = stopped.await;
        },
    ));
    let address = state.lifecycle().ready().await.unwrap();
    let first = opened.clone();
    let client = tokio::spawn(async move {
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        stream
            .write_all(b"GET /hold HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .await
            .unwrap();
        let mut response = Vec::new();
        if hold == Hold::Streams {
            while !String::from_utf8_lossy(&response).contains("first") {
                assert_ne!(stream.read_buf(&mut response).await.unwrap(), 0);
            }
            first.notify_one();
        }
        let _ = stream.read_to_end(&mut response).await;
        String::from_utf8_lossy(&response).into_owned()
    });
    opened.notified().await;

    let started = Instant::now();
    let exit = shutdown(
        Trigger::Natural(0),
        async {
            let _ = stop.send(());
            quitting.notify_one();
            drain_http(host, HTTP_DRAIN_GRACE).await
        },
        pending(),
        PROCESS_SHUTDOWN_TIMEOUT,
    )
    .await;
    let took = started.elapsed();
    drop(writer);
    let got = if hold != Hold::Never {
        client.await.unwrap()
    } else {
        client.abort();
        String::new()
    };
    (exit, took, got)
}

#[tokio::test]
async fn a_request_that_never_ends_does_not_use_up_the_time_to_quit() {
    let (exit, took, _) = quit_with_open_request(Hold::Never).await;
    assert_eq!(exit, Exit::Complete(0));
    assert!(took < HTTP_DRAIN_GRACE + Duration::from_secs(1), "{took:?}");
}

#[tokio::test]
async fn a_request_that_is_being_answered_finishes_before_the_host_quits() {
    let (exit, took, got) = quit_with_open_request(Hold::AnswersAfter(Duration::from_secs(1))).await;
    assert_eq!(exit, Exit::Complete(0));
    assert!(
        took >= Duration::from_secs(1) && took < HTTP_DRAIN_GRACE,
        "{took:?}"
    );
    assert!(
        got.starts_with("HTTP/1.1 200") && got.ends_with("answered"),
        "{got}"
    );
}

#[tokio::test]
async fn an_open_stream_ends_when_the_host_quits() {
    let (exit, took, got) = quit_with_open_request(Hold::Streams).await;
    assert_eq!(exit, Exit::Complete(0));
    assert!(took < Duration::from_secs(1), "{took:?}");
    assert!(got.ends_with("\r\n0\r\n\r\n"), "the client gets a whole answer: {got}");
}
