use serde_json::json;
use tokio::io::AsyncWriteExt;

use super::*;

/// Short waits, so that a test does not sit out two minutes.
const QUICK: Limits = Limits {
    idle: Duration::from_secs(600),
    grace: Duration::from_millis(300),
    start: Duration::from_secs(30),
    operation: Duration::from_secs(30),
};

fn frame(head: Value, pixels: &[u8]) -> Vec<u8> {
    let head = serde_json::to_vec(&head).unwrap();
    let mut frame = (head.len() as u32).to_be_bytes().to_vec();
    frame.extend((pixels.len() as u32).to_be_bytes());
    frame.extend(head);
    frame.extend(pixels);
    frame
}

/// A stand-in for the engine: a shell that writes its process number and the
/// frames it is given, then does `after`.
fn stand_in(after: &str) -> (Launch, std::path::PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut frames = frame(json!({"kind": "ready", "protocol": PROTOCOL}), &[]);
    frames.extend(frame(
        json!({"kind": "event", "type": 2, "payload": "1, 2, 3, 4"}),
        &[],
    ));
    frames.extend(frame(json!({"kind": "reply", "id": 9, "ok": true}), &[]));
    frames.extend(frame(
        json!({"kind": "reply", "id": 1, "ok": true}),
        &[1, 2, 3, 4],
    ));
    std::fs::write(dir.path().join("frames"), frames).unwrap();
    let pid = dir.path().join("pid");
    let mut command = tokio::process::Command::new("/bin/sh");
    command
        .args([
            "-c",
            &format!(r#"echo $$ > "$2"; cat "$1"; {after}"#),
            "stand-in",
        ])
        .arg(dir.path().join("frames"))
        .arg(&pid);
    let launch = Launch {
        command,
        input: b"document".to_vec(),
        folder: tempfile::tempdir().unwrap(),
    };
    (launch, pid, dir)
}

/// Ends when its input is closed, as the engine usually does.
const POLITE: &str = "exec cat > /dev/null";
/// Goes on after its input is closed.
const DEAF: &str = "exec sleep 600 < /dev/null";

fn running(pid: &str) -> bool {
    std::process::Command::new("/bin/kill")
        .args(["-0", pid])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

async fn read_pid(file: &Path) -> String {
    for _ in 0..3000 {
        let pid = std::fs::read_to_string(file).unwrap_or_default();
        if pid.ends_with('\n') {
            return pid.trim().to_owned();
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the stand-in did not start");
}

async fn gone(pid: &str) {
    for _ in 0..3000 {
        if !running(pid) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("process {pid} is still running");
}

fn paint() -> Map<String, Value> {
    control(&json!({"op": "paint", "x": 0, "y": 0, "width": 1, "height": 1, "pixelWidth": 1, "pixelHeight": 1}))
        .unwrap()
}

#[tokio::test]
async fn a_request_gets_its_reply_with_the_callbacks_before_it() {
    let slot = Slot::new();
    let (launch, _, _dir) = stand_in(POLITE);
    let (id, ready) = slot.open(launch, QUICK).await.unwrap();
    assert_eq!(ready.head["kind"], "ready");
    let answer = slot.call(id, paint()).await.unwrap();
    assert_eq!(answer.head["id"], 1);
    assert_eq!(answer.head["events"], json!({"2": "1, 2, 3, 4"}));
    assert_eq!(answer.pixels, [1, 2, 3, 4]);
    slot.close(id).unwrap().await.unwrap();
}

#[tokio::test]
async fn closing_the_document_ends_the_engine_and_removes_its_folder() {
    let slot = Slot::new();
    let (launch, pid, _dir) = stand_in(POLITE);
    let folder = launch.folder.path().to_owned();
    let (id, _) = slot.open(launch, QUICK).await.unwrap();
    let pid = read_pid(&pid).await;
    assert!(running(&pid));
    slot.close(id).unwrap().await.unwrap();
    gone(&pid).await;
    assert!(!folder.exists());
    assert_eq!(slot.call(id, paint()).await.unwrap_err(), Failure::Gone);
}

#[tokio::test]
async fn an_engine_that_ignores_the_closed_input_is_ended() {
    let slot = Slot::new();
    let (launch, pid, _dir) = stand_in(DEAF);
    let (id, _) = slot.open(launch, QUICK).await.unwrap();
    let pid = read_pid(&pid).await;
    slot.close(id).unwrap().await.unwrap();
    gone(&pid).await;
}

#[tokio::test]
async fn another_document_takes_the_place_of_the_first() {
    let slot = Slot::new();
    let (first, first_pid, _a) = stand_in(DEAF);
    let (first, _) = slot.open(first, QUICK).await.unwrap();
    let first_pid = read_pid(&first_pid).await;
    let (second, second_pid, _b) = stand_in(POLITE);
    let (second, _) = slot.open(second, QUICK).await.unwrap();
    // The second one starts only after the first is gone.
    assert!(!running(&first_pid));
    assert!(!slot.alive(first));
    assert!(running(&read_pid(&second_pid).await));
    slot.close(second).unwrap().await.unwrap();
}

#[tokio::test]
async fn an_engine_that_is_not_used_ends() {
    let slot = Slot::new();
    let (launch, pid, _dir) = stand_in(POLITE);
    let limits = Limits {
        idle: Duration::from_millis(200),
        ..QUICK
    };
    let (id, _) = slot.open(launch, limits).await.unwrap();
    gone(&read_pid(&pid).await).await;
    assert_eq!(slot.call(id, paint()).await.unwrap_err(), Failure::Gone);
}

#[tokio::test]
async fn the_watcher_ends_the_engine_when_dsh_is_gone() {
    let sleeper = || {
        tokio::process::Command::new("/bin/sleep")
            .arg("600")
            .kill_on_drop(true)
            .spawn()
            .unwrap()
    };
    let (mut host, mut engine) = (sleeper(), sleeper());
    let folder = tempfile::tempdir().unwrap();
    let mut watch = watch(host.id().unwrap(), engine.id().unwrap(), folder.path()).unwrap();
    host.kill().await.unwrap();
    tokio::time::timeout(Duration::from_secs(30), engine.wait())
        .await
        .expect("the engine outlived DSH")
        .unwrap();
    tokio::time::timeout(Duration::from_secs(30), watch.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(!folder.path().exists());
}

#[tokio::test]
async fn frames_are_read_from_pieces_and_wrong_lengths_are_refused() {
    let bytes = frame(json!({"kind": "reply", "id": 1}), &[5; 8]);
    let (mut engine, mut host) = tokio::io::duplex(3);
    let written = bytes.clone();
    let writer = tokio::spawn(async move { engine.write_all(&written).await });
    let read = read_frame(&mut host).await.unwrap();
    assert_eq!(
        (read.head["id"].as_u64(), read.pixels),
        (Some(1), vec![5; 8])
    );
    writer.await.unwrap().unwrap();

    let huge = [u32::MAX.to_be_bytes(), 0_u32.to_be_bytes()].concat();
    assert_eq!(
        read_frame(&mut huge.as_slice()).await.unwrap_err(),
        Failure::Failed
    );
    let short = &bytes[..bytes.len() - 1];
    assert_eq!(
        read_frame(&mut &short[..]).await.unwrap_err(),
        Failure::Failed
    );
}

#[test]
fn only_read_requests_reach_the_engine() {
    for refused in [
        json!({"op": "save", "path": "/tmp/x"}),
        json!({"op": "command", "command": ".uno:Delete", "arguments": "{}"}),
        json!({"op": "paint", "x": 0, "y": 0, "width": 1, "height": 1, "pixelWidth": 4096, "pixelHeight": 4096}),
    ] {
        assert!(control(&refused).is_none(), "{refused}");
    }
    assert!(control(&json!({"op": "key", "type": 0, "character": 97, "key": 1027})).is_none());
    assert!(control(&json!({"op": "key", "type": 0, "character": 0, "key": 1286})).is_none());
    // Shift and the right arrow.
    assert!(
        control(&json!({"op": "key", "type": 0, "character": 0, "key": 1027 | 4096})).is_some()
    );
    let show = |action: &str| control(&json!({"op": "presentation", "action": action}));
    assert!(show("next").is_some() && show("edit").is_none() && show("start").is_none());
    let large =
        json!({"op": "presentation", "action": "resize", "pixelWidth": 4096, "pixelHeight": 4096});
    assert!(control(&large).is_none());
    let kept = control(&json!({"op": "part", "part": 2, "id": 7, "path": "x"})).unwrap();
    assert_eq!(Value::Object(kept), json!({"op": "part", "part": 2}));
}
