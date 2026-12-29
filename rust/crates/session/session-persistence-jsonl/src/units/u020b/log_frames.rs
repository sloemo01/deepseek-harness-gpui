//! Reads the compressed frames of a stored log on several threads, and the
//! newest events of a log without the rest of it.

use super::{
    JsonlSessionPersistence, StoredLog, ZstdFrameRange, assert_zstd_header_frame,
    decompress_zstd_frame, file_revision, identity_from_metadata, read_stable_jsonl_file,
    scan_zstd_frames,
};
use crate::JsonlCompression;
use crate::codec::{Row, decode_header_line};
use dsh_core::events::{EventEnvelope, SESSION_FORMAT_VERSION, validate_event_sequence};
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_session_session_persistence::{SessionPersistenceError, assert_stored_id, off_worker};

/// A log below this compressed size is read on one thread.
const WORTH_THREADS: usize = 256 << 10;
const MOST_THREADS: usize = 8;
/// How many frames [`JsonlSessionPersistence::read_log_end`] reads first. Each
/// further reading takes twice as many.
const FIRST_FRAMES: usize = 64;

/// The lines of some frames in log order, and what went wrong after them.
type Run = (Vec<(Row, usize)>, Option<SessionPersistenceError>);

pub(super) fn available_workers() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from).min(MOST_THREADS)
}

/// The lines of `frames` in log order, read on several threads. `None` for a
/// log that is not worth them, and for one with a line that spans two frames.
pub(super) fn read_frames(buffer: &[u8], frames: &[ZstdFrameRange], threads: usize) -> Option<Vec<Run>> {
    let bytes = frames.last()?.end - frames[0].start;
    if bytes < WORTH_THREADS || threads < 2 {
        return None;
    }
    // Equal parts of the compressed bytes: frames differ much in size.
    let mut parts = Vec::with_capacity(threads);
    let mut rest = frames;
    while !rest.is_empty() {
        let end = rest[0].start + bytes.div_ceil(threads);
        let (part, after) = rest.split_at(rest.partition_point(|frame| frame.start < end));
        parts.push(part);
        rest = after;
    }
    std::thread::scope(|scope| {
        let runs = parts
            .into_iter()
            .map(|part| scope.spawn(move || read_run(buffer, part)))
            .collect::<Vec<_>>();
        runs.into_iter()
            .map(|run| {
                run.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}

fn read_run(buffer: &[u8], frames: &[ZstdFrameRange]) -> Option<Run> {
    let mut rows = Vec::new();
    for frame in frames {
        match decompress_zstd_frame(&buffer[frame.start..frame.end]) {
            Ok(text) if text.last().is_none_or(|byte| *byte == b'\n') => {
                rows.extend(Row::read_all(&text))
            }
            Ok(_) => return None,
            Err(error) => return Some((rows, Some(error))),
        }
    }
    Some((rows, None))
}

/// The newest events of a stored log, without a gap up to its last one.
#[derive(Debug, Clone)]
pub struct LogEnd {
    pub meta: SessionHeader,
    pub events: Vec<EventEnvelope>,
}

impl JsonlSessionPersistence {
    /// Scan the compressed frame boundaries and validate the header and events
    /// decoded from the end until `enough` accepts them, or all are read. Older
    /// frame contents outside that window are not validated. A complete read
    /// for follow, activation or older history can still report damage there.
    ///
    /// Returns `None` where only a complete read gives the right answer or the
    /// right error: an absent or empty log, a torn frame, damage in the part
    /// checked, another format or encoding, or a log already decoded in memory.
    pub fn read_log_end(
        &self,
        id: &SessionId,
        enough: &mut dyn FnMut(&[EventEnvelope]) -> bool,
    ) -> Result<Option<LogEnd>, SessionPersistenceError> {
        self.read_log_end_inner(id, enough, None)
    }

    /// Like [`Self::read_log_end`], then visits older frames for accounting.
    /// `visit` sees the full returned suffix first, then older chunks in log
    /// order until it returns true. Older chunks omit tool result payloads;
    /// their envelopes are checked, not replayed. An unreadable prefix stops
    /// the visit without invalidating the suffix.
    pub fn read_log_end_with_prefix(
        &self,
        id: &SessionId,
        enough: &mut dyn FnMut(&[EventEnvelope]) -> bool,
        visit: &mut dyn FnMut(&[EventEnvelope]) -> bool,
    ) -> Result<Option<LogEnd>, SessionPersistenceError> {
        self.read_log_end_inner(id, enough, Some(visit))
    }

    fn read_log_end_inner(
        &self,
        id: &SessionId,
        enough: &mut dyn FnMut(&[EventEnvelope]) -> bool,
        prefix: Option<&mut dyn FnMut(&[EventEnvelope]) -> bool>,
    ) -> Result<Option<LogEnd>, SessionPersistenceError> {
        if self.inner.compression != JsonlCompression::Zstd {
            return Ok(None);
        }
        let Some(selected) = self.find_log(id)? else {
            return Ok(None);
        };
        if selected.source_version != u64::from(SESSION_FORMAT_VERSION) {
            return Ok(None);
        }
        off_worker(|| {
            let revision = file_revision(&identity_from_metadata(&std::fs::metadata(
                &selected.source_path,
            )?));
            let memo = self
                .inner
                .cold_log_memo
                .lock()
                .expect("jsonl memo mutex poisoned")
                .get(id.as_str())
                .cloned();
            if matches!(memo, Some(StoredLog::Current(log)) if log.revision == revision) {
                return Ok(None);
            }
            let (buffer, _) = read_stable_jsonl_file(&selected.source_path)?;
            Ok(read_end(&buffer, id, enough, prefix))
        })
    }
}

fn read_end(
    buffer: &[u8],
    id: &SessionId,
    enough: &mut dyn FnMut(&[EventEnvelope]) -> bool,
    prefix: Option<&mut dyn FnMut(&[EventEnvelope]) -> bool>,
) -> Option<LogEnd> {
    let scan = scan_zstd_frames(buffer, None).ok()?;
    let (first, mut unread) = scan.frames.split_first()?;
    if scan.torn_start.is_some() || unread.is_empty() {
        return None;
    }
    let header = decompress_zstd_frame(&buffer[first.start..first.end]).ok()?;
    assert_zstd_header_frame(&header).ok()?;
    let meta = decode_header_line(&header).ok()?;
    assert_stored_id(id, &meta).ok()?;
    let mut events = Vec::new();
    let mut take = FIRST_FRAMES;
    let threads = available_workers();
    while !unread.is_empty() {
        let (before, part) = unread.split_at(unread.len().saturating_sub(take));
        let mut older = frame_events(buffer, part, threads)?;
        older.append(&mut events);
        events = older;
        unread = before;
        take *= 2;
        // Refuses a gap, and an event only a newer version understands.
        validate_event_sequence(&events, events.first()?.seq).ok()?;
        if unread.is_empty() && events[0].seq.get() != 0 {
            return None;
        }
        if enough(&events) {
            break;
        }
    }
    if let Some(visit) = prefix && !visit(&events) {
        let mut next = events.first()?.seq.get();
        while !unread.is_empty() {
            let (before, part) = unread.split_at(unread.len().saturating_sub(FIRST_FRAMES));
            let Some(older) = accounting_prefix(buffer, part, threads) else { break };
            let Some(first) = older.first() else { break };
            if validate_event_sequence(&older, first.seq).is_err()
                || older.last().and_then(|row| row.seq.get().checked_add(1)) != Some(next)
                || (before.is_empty() && first.seq.get() != 0)
            {
                break;
            }
            if visit(&older) {
                break;
            }
            next = first.seq.get();
            unread = before;
        }
    }
    Some(LogEnd { meta, events })
}

fn accounting_prefix(buffer: &[u8], frames: &[ZstdFrameRange], threads: usize) -> Option<Vec<EventEnvelope>> {
    // Compressed byte size is not a good estimate here: repetitive tool output
    // still has to be scanned after decompression. Each worker holds one frame.
    if frames.len() < 16 || threads < 2 {
        return accounting_frames(buffer, frames);
    }
    std::thread::scope(|scope| {
        let parts: Vec<_> = frames.chunks(frames.len().div_ceil(threads))
            .map(|part| scope.spawn(move || accounting_frames(buffer, part))).collect();
        let mut out = Vec::new();
        for part in parts {
            let mut events = part.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
            out.append(&mut events);
        }
        Some(out)
    })
}

fn accounting_frames(buffer: &[u8], frames: &[ZstdFrameRange]) -> Option<Vec<EventEnvelope>> {
    let mut events = Vec::new();
    for frame in frames {
        let text = decompress_zstd_frame(&buffer[frame.start..frame.end]).ok()?;
        if text.last().is_some_and(|byte| *byte != b'\n') {
            return None;
        }
        for line in std::str::from_utf8(&text).ok()?.lines() {
            let Row::Event { event, .. } = Row::read_accounting_prefix(line.as_bytes()) else { return None };
            events.push((*event).ok()?);
        }
    }
    Some(events)
}

fn frame_events(buffer: &[u8], frames: &[ZstdFrameRange], threads: usize) -> Option<Vec<EventEnvelope>> {
    let runs = match read_frames(buffer, frames, threads) {
        Some(runs) => runs,
        None => vec![read_run(buffer, frames)?],
    };
    let mut events = Vec::new();
    for (rows, failed) in runs {
        if failed.is_some() {
            return None;
        }
        for (row, _) in rows {
            let Row::Event { event, .. } = row else { return None };
            events.push((*event).ok()?);
        }
    }
    Some(events)
}

#[cfg(test)]
#[path = "log_frames_tests.rs"]
mod tests;
