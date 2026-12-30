//! Archive reads accept an exact, typed reference from the named Session only.
//! Do not walk arbitrary JSON: plugin payloads and tool input are not evidence
//! that a user attached an object (session-log-export/src/archive.ts).
use super::{BrowserBackend, EventEnvelope, RemoteFailure, Value, failure, internal};
use base64::{Engine as _, engine::general_purpose::STANDARD, write::EncoderWriter};
use dsh_attachment_attachment::units::u009a::{
    AttachmentError, FileAttachmentRef, ImageAttachmentRef,
};
use futures::StreamExt;
use serde::Deserialize;
use std::io::Write;

// The client accepts 96 MiB including the JSON envelope. Leave headroom
// for the envelope after base64 expansion and reject before allocating.
const MAX_RAW_BYTES: u64 = 71 * 1024 * 1024;
fn check_size(bytes: u64) -> Result<(), RemoteFailure> {
    if bytes > MAX_RAW_BYTES {
        return Err(failure(
            "session/export-too-large",
            "attachment exceeds the export response limit",
        ));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Request {
    session_id: String,
    kind: String,
    attachment: Value,
}

impl Request {
    fn present_in(&self, event: &EventEnvelope) -> bool {
        let block = |item: &Value| {
            item.get("type").and_then(Value::as_str) == Some(self.kind.as_str())
                && item.get("attachment") == Some(&self.attachment)
        };
        let content = |items: &Value| {
            items
                .as_array()
                .is_some_and(|items| items.iter().any(block))
        };
        let data = &event.data;
        match event.kind.as_str() {
            "user/message" | "tool/ptc-dispatch" => content(&data["content"]),
            "system/message" | "developer/message" | "tool/result" | "team/message/queued" => {
                content(&data["message"]["content"])
            }
            "agent/inbox/spliced" => data["inserted"].as_array().is_some_and(|messages| {
                messages.iter().any(|message| content(&message["content"]))
            }),
            "compaction/summary" => content(&data["summary"]) || content(&data["rawOutput"]),
            "assistant/message" | "assistant/attempt" => {
                (event.kind == "assistant/message" && content(&data["message"]["content"]))
                    || data["stream"].as_array().is_some_and(|records| {
                        records.iter().any(|record| {
                            record["type"] == "chunk"
                                && record["chunk"]["type"] == "block-end"
                                && block(&record["chunk"]["block"])
                        })
                    })
            }
            _ => false,
        }
    }
}

fn unreadable(error: AttachmentError) -> Result<Value, RemoteFailure> {
    match error.code {
        "ATTACHMENT_NOT_FOUND" | "INVALID_ATTACHMENT_REF" => Ok(Value::Null),
        _ => Err(failure(error.code, error.message)),
    }
}

impl BrowserBackend {
    pub(super) async fn export_attachment(&self, request: Request) -> Result<Value, RemoteFailure> {
        let declared = self.with_session(&request.session_id, |header, events| {
            header.id.as_str() == request.session_id
                && request.attachment.is_object()
                && events.iter().any(|event| request.present_in(event))
        }).await?;
        if !declared {
            return Ok(Value::Null);
        }
        let data = match request.kind.as_str() {
            "image" => {
                let Ok(reference) =
                    serde_json::from_value::<ImageAttachmentRef>(request.attachment)
                else {
                    return Ok(Value::Null);
                };
                check_size(reference.bytes)?;
                match self.export_store.read_image(&reference).await {
                    Ok(image) => {
                        check_size(image.data.len() as u64)?;
                        STANDARD.encode(image.data)
                    }
                    Err(error) => return unreadable(error),
                }
            }
            "file" => {
                let Ok(reference) = serde_json::from_value::<FileAttachmentRef>(request.attachment)
                else {
                    return Ok(Value::Null);
                };
                check_size(reference.bytes)?;
                let mut total = 0u64;
                let mut chunks = self.export_store.read_file_stream(&reference);
                // Encode incrementally: a large file need not coexist with its base64 copy.
                let mut encoded = EncoderWriter::new(Vec::new(), &STANDARD);
                while let Some(chunk) = chunks.next().await {
                    match chunk {
                        Ok(bytes) => {
                            total = total.saturating_add(bytes.len() as u64);
                            check_size(total)?;
                            encoded
                                .write_all(&bytes)
                                .map_err(|e| internal(e.to_string()))?;
                        }
                        Err(error) => return unreadable(error),
                    }
                }
                String::from_utf8(encoded.finish().map_err(|e| internal(e.to_string()))?)
                    .map_err(|e| internal(e.to_string()))?
            }
            _ => return Ok(Value::Null),
        };
        Ok(Value::Object(
            [("data".into(), Value::String(data))].into_iter().collect(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::super::event;
    use super::*;
    use serde_json::json;
    #[test]
    fn session_export_caps_raw_bytes_before_base64_expansion() {
        assert!(check_size(MAX_RAW_BYTES).is_ok());
        assert_eq!(
            check_size(MAX_RAW_BYTES + 1).unwrap_err().code,
            "session/export-too-large"
        );
    }

    #[test]
    fn session_export_checks_only_declared_blocks_and_completed_attempts() {
        let attachment = json!({"attachmentId":"sha256:fixture","name":"sample","bytes":1});
        let request = Request {
            session_id: "first".into(),
            kind: "file".into(),
            attachment: attachment.clone(),
        };
        let block = json!({"type":"file","attachment":attachment});
        let has = |kind, data| request.present_in(&event(kind, 0, data).unwrap());
        for (kind, data) in [
            ("user/message", json!({"content":[block]})),
            ("tool/ptc-dispatch", json!({"content":[block]})),
            ("tool/result", json!({"message":{"content":[block]}})),
            ("assistant/message", json!({"message":{"content":[block]}})),
            (
                "agent/inbox/spliced",
                json!({"inserted":[{"content":[block]}]}),
            ),
            ("compaction/summary", json!({"rawOutput":[block]})),
            (
                "assistant/attempt",
                json!({"stream":[{"type":"chunk","chunk":{"type":"block-end","block":block}}]}),
            ),
        ] {
            assert!(has(kind, data), "{kind}");
        }
        assert!(!has("plugin/payload", json!({"content":[block]})));
        assert!(!has(
            "assistant/attempt",
            json!({"message":{"content":[block]}})
        ));
        assert!(!has(
            "assistant/message",
            json!({"stream":[{"type":"chunk","chunk":{"type":"block-start","block":block}}]})
        ));
        assert!(!has(
            "user/message",
            json!({"content":[{"type":"image","attachment":attachment}]})
        ));
        assert!(!has(
            "user/message",
            json!({"content":[{"type":"file","attachment":{"attachmentId":"sha256:fixture"}}]})
        ));
    }
}
