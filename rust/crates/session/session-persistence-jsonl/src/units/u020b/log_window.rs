//! Bounded reads at a sequence cut in a current compressed Session log.

use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::os::unix::fs::FileExt;

use dsh_core::events::{EventEnvelope, SESSION_FORMAT_VERSION, validate_event_sequence};
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_session_session_persistence::{SessionPersistenceError, assert_stored_id, off_worker};
use serde::Deserialize;

use super::{
    JsonlCompression, JsonlSessionPersistence, ZstdFrameRange, assert_zstd_header_frame,
    decompress_zstd_frame, identity_equal, identity_from_metadata, scan_zstd_ranges,
};
use crate::codec::{Row, decode_header_line};

const PAGE_FRAMES: usize = 64;

/// A contiguous backwards window, with the observed end of the same file revision.
pub struct LogWindow {
    pub meta: SessionHeader,
    pub events: Vec<EventEnvelope>,
    pub last_seq: u64,
}

impl JsonlSessionPersistence {
    /// Read a window ending below `before` without unpacking intervening events.
    /// `enough` accepts the window or asks for another batch of preceding frames.
    /// `prefix` may visit older batches without retaining them in the result.
    /// Formats without independent frames and ambiguous or changed reads return
    /// `None`, leaving the normal reader to report the authoritative result.
    pub fn read_log_window(
        &self,
        id: &SessionId,
        before: u64,
        single: bool,
        enough: &mut dyn FnMut(&[EventEnvelope]) -> bool,
        prefix: Option<&mut dyn FnMut(&[EventEnvelope]) -> bool>,
    ) -> Result<Option<LogWindow>, SessionPersistenceError> {
        if self.inner.compression != JsonlCompression::Zstd {
            return Ok(None);
        }
        let Some(source) = self.find_log(id)? else {
            return Ok(None);
        };
        if source.source_version != u64::from(SESSION_FORMAT_VERSION) {
            return Ok(None);
        }
        off_worker(|| {
            let file = File::open(&source.source_path)?;
            let identity = identity_from_metadata(&file.metadata()?);
            let window = usize::try_from(identity.size)
                .ok()
                .and_then(|len| read_window(&file, len, id, before, single, enough, prefix));
            let current = identity_from_metadata(&fs::metadata(&source.source_path)?);
            Ok(window.filter(|_| identity_equal(&identity, &current)))
        })
    }
}

fn read_window(
    file: &File,
    len: usize,
    id: &SessionId,
    before: u64,
    single: bool,
    enough: &mut dyn FnMut(&[EventEnvelope]) -> bool,
    prefix: Option<&mut dyn FnMut(&[EventEnvelope]) -> bool>,
) -> Option<LogWindow> {
    let mut index = BufReader::new(file);
    let mut next_byte = 0;
    let scan = scan_zstd_ranges(len, None, |offset, bytes| {
        index
            .seek_relative((offset - next_byte) as i64)
            .map_err(|error| error.to_string())?;
        index.read_exact(bytes).map_err(|error| error.to_string())?;
        next_byte = offset + bytes.len();
        Ok(())
    })
    .ok()?;
    let (header, frames) = scan.frames.split_first()?;
    if scan.torn_start.is_some() {
        return None;
    }
    let header = frame_bytes(file, header)?;
    assert_zstd_header_frame(&header).ok()?;
    let meta = decode_header_line(&header).ok()?;
    assert_stored_id(id, &meta).ok()?;
    let last_seq = frame_last_seq(file, frames.last()?)?;
    let before = before.min(last_seq.checked_add(1)?);
    let Some(tail_seq) = before.checked_sub(1) else {
        return Some(LogWindow {
            meta,
            events: Vec::new(),
            last_seq,
        });
    };

    // Every published frame ends at a line boundary. Probe its last sequence
    // without parsing the payload, then validate all events in the selected window.
    let (mut lo, mut hi) = (0, frames.len() - 1);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if frame_last_seq(file, &frames[mid])? < tail_seq {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let mut unread = &frames[..=lo];
    let mut events = Vec::new();
    let mut take = if single { 1 } else { PAGE_FRAMES };
    while !unread.is_empty() {
        let (older, batch) = unread.split_at(unread.len().saturating_sub(take));
        let mut head = frame_events(file, batch)?;
        if events.is_empty() {
            head.retain(|event| event.seq.get() < before);
            if head.last()?.seq.get() != tail_seq {
                return None;
            }
        }
        head.append(&mut events);
        events = head;
        unread = older;
        let first = events.first()?.seq;
        validate_event_sequence(&events, first).ok()?;
        if unread.is_empty() && first.get() != 0 {
            return None;
        }
        if enough(&events) {
            break;
        }
        take = take.saturating_mul(2);
    }
    if let Some(visit) = prefix
        && !visit(&events)
    {
        let mut next = events.first()?.seq.get();
        while !unread.is_empty() {
            let (older, batch) = unread.split_at(unread.len().saturating_sub(PAGE_FRAMES));
            let Some(head) = frame_events(file, batch) else {
                break;
            };
            let Some(first) = head.first() else { break };
            if validate_event_sequence(&head, first.seq).is_err()
                || head.last().and_then(|event| event.seq.get().checked_add(1)) != Some(next)
                || (older.is_empty() && first.seq.get() != 0)
            {
                break;
            }
            if visit(&head) {
                break;
            }
            next = first.seq.get();
            unread = older;
        }
    }
    Some(LogWindow {
        meta,
        events,
        last_seq,
    })
}

fn frame_bytes(file: &File, frame: &ZstdFrameRange) -> Option<Vec<u8>> {
    let mut compressed = vec![0; frame.end - frame.start];
    file.read_exact_at(&mut compressed, frame.start as u64)
        .ok()?;
    decompress_zstd_frame(&compressed).ok()
}

fn frame_last_seq(file: &File, frame: &ZstdFrameRange) -> Option<u64> {
    #[derive(Deserialize)]
    struct Seq {
        seq: u64,
    }
    let bytes = frame_bytes(file, frame)?;
    let last = bytes
        .strip_suffix(b"\n")?
        .rsplit(|byte| *byte == b'\n')
        .next()?;
    serde_json::from_slice::<Seq>(last)
        .ok()
        .map(|event| event.seq)
}

fn frame_events(file: &File, frames: &[ZstdFrameRange]) -> Option<Vec<EventEnvelope>> {
    let mut events = Vec::new();
    for frame in frames {
        let bytes = frame_bytes(file, frame)?;
        if bytes.last() != Some(&b'\n') {
            return None;
        }
        for (row, _) in Row::read_all(&bytes) {
            let Row::Event { event, .. } = row else {
                return None;
            };
            events.push((*event).ok()?);
        }
    }
    Some(events)
}
