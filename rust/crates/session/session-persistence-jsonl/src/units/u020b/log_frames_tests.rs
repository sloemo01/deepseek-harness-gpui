use super::super::{SessionFormatRecovery, SessionLogScanner, compress_zstd_frame, log_path};
use super::*;
use dsh_core::ids::SessionSeq;
use dsh_prelude::serde_json::json;
use std::path::PathBuf;

const ID: &str = "long";
const PARALLEL_WORKERS: usize = 4;

/// Text that hardly compresses, so that a log of it is long on disk too.
fn noise(seed: u64, length: usize) -> String {
    let mut state = seed.wrapping_mul(2_654_435_761) as u32 | 1;
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            char::from(33 + (state % 90) as u8)
        })
        .collect()
}

fn line(seq: u64) -> String {
    let event = EventEnvelope {
        kind: if seq % 5 == 4 {
            "turn/end"
        } else {
            "turn/start"
        }
        .into(),
        seq: SessionSeq::try_from(seq).unwrap(),
        time: 100 + seq as i64,
        data: json!({ "turn": seq / 5, "noise": noise(seq, 1_000) }).into(),
        ignorable: None,
        surface_op: None,
        source_event_seqs: None,
    };
    dsh_prelude::serde_json::to_string(&event).unwrap() + "\n"
}

fn header_line() -> String {
    crate::codec::encode_header_line(&SessionHeader::new(SessionId::from(ID), 100), None).unwrap() + "\n"
}

fn frames(texts: impl IntoIterator<Item = String>) -> Vec<u8> {
    let texts = std::iter::once(header_line()).chain(texts);
    texts
        .flat_map(|text| compress_zstd_frame(text.as_bytes()).unwrap())
        .collect()
}

/// Three events to a frame.
fn long_log(events: u64) -> Vec<String> {
    let lines = (0..events).map(line).collect::<Vec<_>>();
    lines.chunks(3).map(<[String]>::concat).collect()
}

fn service(name: &str) -> (JsonlSessionPersistence, PathBuf) {
    let id = dsh_prelude::uuid::Uuid::new_v4().simple().to_string();
    let root = std::env::temp_dir().join(format!("dsh-jsonl-frames-{name}-{id}"));
    std::fs::create_dir_all(&root).unwrap();
    let service = JsonlSessionPersistence::open_root(&root, JsonlCompression::Zstd).unwrap();
    let path = log_path(&root, None, &SessionId::from(ID), JsonlCompression::Zstd).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    (service, path)
}

/// The events of `bytes`, or the error, as `decode_zstd_log` gives them for a
/// short log, which one thread reads.
fn read_in_order(bytes: &[u8]) -> Result<Vec<EventEnvelope>, String> {
    let scan = scan_zstd_frames(bytes, None).unwrap();
    let text = |frame: &ZstdFrameRange| decompress_zstd_frame(&bytes[frame.start..frame.end]);
    let header = text(&scan.frames[0]).unwrap();
    let mut scanner = SessionLogScanner::new(&header, SessionFormatRecovery::Recoverable).unwrap();
    for frame in &scan.frames[1..] {
        let text = text(frame).map_err(|error| error.to_string())?;
        scanner.write(&text).map_err(|error| error.to_string())?;
    }
    let complete = scanner.checkpoint();
    if complete.committed_bytes != complete.input_bytes {
        let text = "corrupt Zstandard session log: complete frame contains a torn JSONL record";
        return Err(super::super::corruption(text).to_string());
    }
    Ok(scanner.finish().map_err(|error| error.to_string())?.events)
}

fn read_with_workers(bytes: &[u8], workers: usize) -> Result<Vec<EventEnvelope>, String> {
    let (service, _) = service("decode");
    let log = service
        .decode_zstd_log(bytes, workers)
        .map_err(|error| error.to_string())?;
    Ok(log.2)
}

fn uses_threads(bytes: &[u8], workers: usize) -> bool {
    let scan = scan_zstd_frames(bytes, None).unwrap();
    read_frames(bytes, &scan.frames[1..], workers).is_some()
}

#[test]
fn a_long_log_reads_the_same_on_several_threads() {
    let bytes = frames(long_log(900));
    assert!(!uses_threads(&bytes, 1));
    assert!(uses_threads(&bytes, PARALLEL_WORKERS), "{} bytes", bytes.len());
    let events = read_with_workers(&bytes, PARALLEL_WORKERS).unwrap();
    assert_eq!(events.len(), 900);
    assert_eq!(events, read_with_workers(&bytes, 1).unwrap());
}

#[test]
fn a_damaged_line_gives_the_same_result_on_several_threads() {
    let broken = |at: usize, text: &str| {
        let mut texts = long_log(900);
        texts[at] = text.to_owned();
        frames(texts)
    };
    let gap = line(700);
    for (name, bytes) in [
        ("before a turn that ended", broken(120, "{\"type\":\n")),
        ("in the last turn", broken(299, "not json\n")),
        ("a gap in the numbers", broken(120, &gap)),
        ("a gap at the end", broken(299, &gap)),
        ("no event", broken(299, "[1,2]\n")),
        ("nothing but a line end", broken(120, "\n")),
    ] {
        assert!(!uses_threads(&bytes, 1), "{name}");
        assert!(uses_threads(&bytes, PARALLEL_WORKERS), "{name}");
        assert_eq!(read_with_workers(&bytes, PARALLEL_WORKERS), read_with_workers(&bytes, 1), "{name}");
    }
}

#[test]
fn a_line_across_two_frames_is_read_by_one_thread() {
    let mut texts = long_log(900);
    let rest = texts[150].split_off(700);
    texts.insert(151, rest);
    let bytes = frames(texts);
    assert!(!uses_threads(&bytes, PARALLEL_WORKERS));
    let events = read_with_workers(&bytes, PARALLEL_WORKERS).unwrap();
    assert_eq!(events.len(), 900);
    assert_eq!(events, read_with_workers(&bytes, 1).unwrap());
}

#[test]
fn the_end_of_a_log_is_read_without_its_start() {
    let (service, path) = service("end");
    std::fs::write(&path, frames(long_log(900))).unwrap();
    let mut readings = Vec::new();
    let end = service
        .read_log_end(&SessionId::from(ID), &mut |events| {
            readings.push(events.len());
            events.len() >= 400
        })
        .unwrap()
        .unwrap();
    assert_eq!(readings, [192, 576], "64 frames, then 128 more");
    assert_eq!(end.meta.id, SessionId::from(ID));
    let all = read_in_order(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(end.events, all[900 - 576..]);

    let all_read = service
        .read_log_end(&SessionId::from(ID), &mut |_| false)
        .unwrap()
        .unwrap();
    assert_eq!(all_read.events, all, "never enough: the whole log");
    assert!(service.inner.cold_log_memo.lock().unwrap().is_empty());
}

#[test]
fn an_accounting_prefix_keeps_its_sequences_without_tool_bodies() {
    let lines = (0..32).map(|seq| {
        if seq % 2 == 0 {
            line(seq)
        } else {
            json!({"type":"tool/result","seq":seq,"time":seq,"surfaceOp":"append","data":{
                "message":{"source":{"kind":"tool","callId":"fixture"},"content":[{"type":"text","text":noise(seq, 6000)}]}
            }}).to_string() + "\n"
        }
    });
    let compressed = frames(lines);
    let scan = scan_zstd_frames(&compressed, None).unwrap();
    let full = frame_events(&compressed, &scan.frames[1..], PARALLEL_WORKERS).unwrap();
    let prefix = accounting_prefix(&compressed, &scan.frames[1..], PARALLEL_WORKERS).unwrap();
    assert_eq!(prefix, accounting_prefix(&compressed, &scan.frames[1..], 1).unwrap());
    assert!(validate_event_sequence(&prefix, SessionSeq::try_from(0).unwrap()).is_ok());
    for (small, original) in prefix.iter().zip(full.iter()) {
        assert_eq!(small.seq, original.seq);
        assert_eq!(small.kind, original.kind);
        if original.kind == "tool/result" {
            assert!(small.data.is_null() && !original.data.is_null());
        } else {
            assert_eq!(small.data, original.data);
        }
    }
}

#[test]
fn an_end_that_is_not_certain_is_left_to_a_complete_read() {
    let (service, path) = service("uncertain");
    let id = SessionId::from(ID);
    let mut any = |_: &[EventEnvelope]| true;
    assert!(
        service.read_log_end(&id, &mut any).unwrap().is_none(),
        "no log"
    );

    let good = frames(long_log(300));
    let mut last_broken = long_log(300);
    *last_broken.last_mut().unwrap() = "not json\n".into();
    let mut gap = long_log(300);
    gap.remove(95);
    for (name, bytes) in [
        ("torn", good[..good.len() - 4].to_vec()),
        ("a damaged line", frames(last_broken)),
        ("a gap", frames(gap)),
        ("no event", frames([])),
    ] {
        std::fs::write(&path, bytes).unwrap();
        assert!(
            service.read_log_end(&id, &mut any).unwrap().is_none(),
            "{name}"
        );
    }
    std::fs::write(&path, &good).unwrap();
    assert!(service.read_log_end(&id, &mut any).unwrap().is_some());
}

#[test]
fn readers_that_open_a_chat_together_share_one_decoded_log() {
    let (service, path) = service("together");
    std::fs::write(&path, frames(long_log(900))).unwrap();
    let id = SessionId::from(ID);
    let logs = std::thread::scope(|scope| {
        let read = || scope.spawn(|| service.read_changed_log(&path, &id).unwrap());
        let reads = [read(), read(), read(), read()];
        reads.map(|read| read.join().unwrap())
    });
    assert!(logs.iter().all(|log| std::sync::Arc::ptr_eq(log, &logs[0])));

    let mut more = long_log(900);
    more.push(line(900));
    std::fs::write(&path, frames(more)).unwrap();
    let changed = service.read_changed_log(&path, &id).unwrap();
    assert!(
        !std::sync::Arc::ptr_eq(&changed, &logs[0]),
        "the file changed"
    );
}
