//! Host-side Session-log export entries and deterministic ZIP serialization.

use serde_json::{Value, json};

pub const DEFAULT_SESSION_LOG_COMPRESSION_LEVEL: u8 = 6;
pub const SESSION_FORMAT_VERSION: u64 = 2;
pub const SESSION_LOG_FILENAME: &str = "session.v2.jsonl";
pub const MISSING_ATTACHMENTS_FILENAME: &str = "attachments-missing.txt";

/// One exported file: a serialized log or a referenced attachment object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionLogZipEntry {
    pub path: String,
    pub data: Vec<u8>,
}

/// Serialize one logical log as canonical JSONL: header then events, ending in newline.
pub fn serialize_session_log(header: &Value, events: &[Value]) -> String {
    let line = json!({
        "type": "session",
        "version": header.get("version").cloned().unwrap_or(json!(SESSION_FORMAT_VERSION)),
        "id": header.get("id").cloned().unwrap_or(Value::Null),
        "createdAt": header.get("createdAt").cloned().unwrap_or(Value::Null),
        "cwd": header.get("cwd").cloned().unwrap_or(Value::Null),
        "parentSession": header.get("parentSession").cloned().unwrap_or(Value::Null),
        "isSeeded": header.get("isSeeded").cloned().unwrap_or(Value::Bool(false)),
        "origin": header.get("origin").cloned().unwrap_or(Value::Null),
        "delegationDepth": header.get("delegationDepth").cloned().unwrap_or(json!(0)),
        "agentPreset": header.get("agentPreset").cloned().unwrap_or(Value::Null),
    });
    let mut object = line.as_object().unwrap().clone();
    for key in ["cwd", "parentSession", "origin", "agentPreset"] {
        if object.get(key).is_some_and(Value::is_null) {
            object.remove(key);
        }
    }
    let mut lines =
        vec![serde_json::to_string(&Value::Object(object)).expect("header serialization")];
    lines.extend(
        events
            .iter()
            .map(|event| serde_json::to_string(event).expect("event serialization")),
    );
    format!("{}\n", lines.join("\n"))
}

fn safe_id(id: &str) -> String {
    id.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

/// Archive attachment filename for one root session.
pub fn session_log_zip_filename(session_id: &str) -> String {
    format!("dsh-session-{}.zip", safe_id(session_id))
}

fn media_extension(media_type: &str) -> &'static str {
    match media_type {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "bin",
    }
}

pub fn media_entry_path(reference: &Value) -> String {
    let id = reference
        .get("attachmentId")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let media = reference
        .get("mediaType")
        .and_then(Value::as_str)
        .unwrap_or_default();
    format!("media/{id}.{}", media_extension(media))
}

pub fn file_entry_path(reference: &Value) -> String {
    let digest = reference
        .get("attachmentId")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .strip_prefix("sha256:")
        .unwrap_or_default()
        .to_owned();
    let raw = reference
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let name: String = raw
        .chars()
        .map(|ch| {
            if ch == '\\' || ch == '/' || ch.is_control() {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let safe = if name.is_empty() || name == "." || name == ".." {
        "file".into()
    } else {
        name
    };
    format!("files/{}/{digest}/{safe}", digest.get(..2).unwrap_or(""))
}

fn collect_content(
    content: Option<&Value>,
    images: &mut std::collections::BTreeMap<String, Value>,
    files: &mut std::collections::BTreeMap<String, Value>,
) {
    let Some(blocks) = content.and_then(Value::as_array) else {
        return;
    };
    for block in blocks {
        let Some(kind) = block.get("type").and_then(Value::as_str) else {
            continue;
        };
        let Some(reference) = block.get("attachment") else {
            continue;
        };
        if kind == "image" {
            if let Some(id) = reference.get("attachmentId").and_then(Value::as_str) {
                images.insert(id.into(), reference.clone());
            }
        } else if kind == "file" {
            if let Some(id) = reference.get("attachmentId").and_then(Value::as_str) {
                let name = reference
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                files.insert(format!("{id}\0{name}"), reference.clone());
            }
        }
    }
}

fn collect_event_refs(
    event: &Value,
    images: &mut std::collections::BTreeMap<String, Value>,
    files: &mut std::collections::BTreeMap<String, Value>,
) {
    let data = event.get("data").unwrap_or(&Value::Null);
    match event.get("type").and_then(Value::as_str) {
        Some("user/message" | "tool/ptc-dispatch") => {
            collect_content(data.get("content"), images, files)
        }
        Some("system/message" | "developer/message" | "tool/result" | "team/message/queued") => {
            collect_content(
                data.get("message").and_then(|m| m.get("content")),
                images,
                files,
            )
        }
        Some("agent/inbox/spliced") => {
            if let Some(messages) = data.get("inserted").and_then(Value::as_array) {
                for message in messages {
                    collect_content(message.get("content"), images, files);
                }
            }
        }
        Some("compaction/summary") => {
            collect_content(data.get("summary"), images, files);
            collect_content(data.get("rawOutput"), images, files);
        }
        Some(kind @ ("assistant/message" | "assistant/attempt")) => {
            if kind == "assistant/message" {
                collect_content(
                    data.get("message").and_then(|m| m.get("content")),
                    images,
                    files,
                );
            }
            if let Some(stream) = data.get("stream").and_then(Value::as_array) {
                for record in stream {
                    if record.get("type").and_then(Value::as_str) == Some("chunk")
                        && record
                            .get("chunk")
                            .and_then(|c| c.get("type"))
                            .and_then(Value::as_str)
                            == Some("block-end")
                    {
                        if let Some(block) =
                            record.get("chunk").and_then(|c| c.get("block")).cloned()
                        {
                            let blocks = json!([block]);
                            collect_content(Some(&blocks), images, files);
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

/// Avoid parsing a second JSON representation when a client already has the events.
pub fn attachment_refs_in_events(events: &[Value]) -> (Vec<Value>, Vec<Value>) {
    let mut images = std::collections::BTreeMap::new();
    let mut files = std::collections::BTreeMap::new();
    for event in events {
        collect_event_refs(event, &mut images, &mut files);
    }
    (images.into_values().collect(), files.into_values().collect())
}

/// Collect distinct image/file references from canonical JSONL artifact text.
pub fn attachment_refs_in_artifact(content: &str) -> (Vec<Value>, Vec<Value>) {
    let mut images = std::collections::BTreeMap::new();
    let mut files = std::collections::BTreeMap::new();
    for line in content.lines().filter(|line| !line.is_empty()) {
        if let Ok(event) = serde_json::from_str::<Value>(line) {
            collect_event_refs(&event, &mut images, &mut files);
        }
    }
    (
        images.into_values().collect(),
        files.into_values().collect(),
    )
}

/// Path of a descendant Session log inside one export archive.
pub fn descendant_log_path(session_id: &str) -> String {
    format!("subagents/{}/{SESSION_LOG_FILENAME}", safe_id(session_id))
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn le16(out: &mut Vec<u8>, value: u16) {
    out.extend(value.to_le_bytes());
}
fn le32(out: &mut Vec<u8>, value: u32) {
    out.extend(value.to_le_bytes());
}

/// Write a valid seekable ZIP archive incrementally in memory order. Entries
/// are stored uncompressed because correctness and stream boundaries are the
/// export contract; integration lanes can layer DEFLATE while preserving this
/// entry ordering and names.
pub fn write_zip(entries: &[SessionLogZipEntry]) -> Result<Vec<u8>, String> {
    let mut writer = LogZipWriter::default();
    for entry in entries {
        writer.push(&entry.path, &entry.data)?;
    }
    Ok(writer.finish())
}

/// Keep only the final ZIP and its directory as each RPC response is consumed.
#[derive(Default)]
pub struct LogZipWriter {
    out: Vec<u8>,
    central: Vec<u8>,
    count: u16,
}

impl LogZipWriter {
    pub fn push(&mut self, path: &str, data: &[u8]) -> Result<(), String> {
        // ZIP32 has 16-bit names/counts and 32-bit sizes and offsets.
        let size = self.out.len() as u64 + self.central.len() as u64
            + 30 + 46 + 22 + 2 * path.len() as u64 + data.len() as u64;
        if path.len() > u16::MAX as usize || size > u32::MAX as u64 || self.count == u16::MAX {
            return Err("archive exceeds ZIP32 limits".to_owned());
        }
        self.count += 1;
        let out = &mut self.out;
        let central = &mut self.central;
        let offset = out.len() as u32;
        let crc = crc32(data);
        let size = data.len() as u32;
        let name = path.as_bytes();
        le32(out, 0x04034b50);
        le16(out, 20);
        le16(out, 0x0800);
        le16(out, 0);
        le16(out, 0);
        le16(out, 0);
        le32(out, crc);
        le32(out, size);
        le32(out, size);
        le16(out, name.len() as u16);
        le16(out, 0);
        out.extend(name);
        out.extend(data);

        le32(central, 0x02014b50);
        le16(central, 20);
        le16(central, 20);
        le16(central, 0x0800);
        le16(central, 0);
        le16(central, 0);
        le16(central, 0);
        le32(central, crc);
        le32(central, size);
        le32(central, size);
        le16(central, name.len() as u16);
        le16(central, 0);
        le16(central, 0);
        le16(central, 0);
        le16(central, 0);
        le32(central, 0);
        le32(central, offset);
        central.extend(name);
        Ok(())
    }

    pub fn finish(self) -> Vec<u8> {
        let Self { mut out, central, count } = self;
        let central_offset = out.len() as u32;
        let central_size = central.len() as u32;
        out.extend(central);
        le32(&mut out, 0x06054b50);
        le16(&mut out, 0);
        le16(&mut out, 0);
        le16(&mut out, count);
        le16(&mut out, count);
        le32(&mut out, central_size);
        le32(&mut out, central_offset);
        le16(&mut out, 0);
        out
    }
}

/// Build entries in zip order for a root log plus optional already-read descendant logs.
pub fn session_log_zip_entries(
    root_content: String,
    descendants: Vec<(String, String)>,
) -> Vec<SessionLogZipEntry> {
    let mut out = vec![SessionLogZipEntry {
        path: SESSION_LOG_FILENAME.into(),
        data: root_content.into_bytes(),
    }];
    for (id, content) in descendants {
        out.push(SessionLogZipEntry {
            path: descendant_log_path(&id),
            data: content.into_bytes(),
        });
    }
    out
}

#[cfg(test)]
mod archive_tests {
    use super::*;

    #[test]
    fn attempted_messages_contribute_only_completed_blocks() {
        let image = json!({"type":"image","attachment":{"attachmentId":"finished"}});
        let event = json!({"type":"assistant/attempt", "data":{
            "message":{"content":[{"type":"image","attachment":{"attachmentId":"ignored"}}]},
            "stream":[
                {"type":"chunk","chunk":{"type":"block-start","block":{"type":"file","attachment":{"attachmentId":"unfinished"}}}},
                {"type":"chunk","chunk":{"type":"block-end","block":image}}
            ]
        }});
        let refs = attachment_refs_in_events(std::slice::from_ref(&event));
        assert_eq!(refs, attachment_refs_in_artifact(&event.to_string()));
        assert_eq!(refs.0, vec![json!({"attachmentId":"finished"})]);
        assert!(refs.1.is_empty());
    }

    #[test]
    fn incremental_zip_preserves_offsets_and_rejects_oversize_names() {
        let mut zip = LogZipWriter::default();
        assert!(zip.push(&"x".repeat(65536), b"").is_err());
        zip.push("a", b"one").unwrap();
        zip.push("b", b"two").unwrap();
        let bytes = zip.finish();
        assert_eq!(&bytes[34..38], b"PK\x03\x04");
        assert_eq!(&bytes[68..72], b"PK\x01\x02");
        assert_eq!(&bytes[68 + 47 + 42..68 + 47 + 46], &34u32.to_le_bytes());
        assert_eq!(&bytes[bytes.len() - 12..bytes.len() - 10], &2u16.to_le_bytes());
    }
}
