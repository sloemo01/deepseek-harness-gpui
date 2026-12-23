//! codex-image-references.js:58–165, codex-images.js:153–189, codex-image-decode.js:137–160.
//! Resolve references only against the active session surface. A path is a key,
//! never an instruction to open a local file.
use crate::tools::{Failure, Fault};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
fn normalized(raw: &str) -> Option<String> {
    let full = raw.strip_prefix("sha256:");
    let id = full.unwrap_or(raw);
    (id.len() == 64
        && id.bytes().all(|b| {
            b.is_ascii_digit()
                || matches!(b, b'a'..=b'f')
                || (full.is_none() && matches!(b, b'A'..=b'F'))
        }))
    .then(|| format!("sha256:{}", id.to_ascii_lowercase()))
}
fn invalid_id(raw: &str) -> Failure {
    let file_name = raw.rsplit_once('.').is_some_and(|(_, extension)| {
        (1..=16).contains(&extension.len())
            && extension.bytes().all(|b| b.is_ascii_alphanumeric())
    });
    Failure::invalid(if raw.contains(['/', '\\']) || file_name {
        "referenceImages attachmentId is a file path or filename; call read_image on that file and retry with its complete sha256:<64 lowercase hex> attachment reference. Do not omit referenceImages or fall back to new image generation."
    } else {
        "referenceImages attachmentId must be sha256:<64 lowercase hex> copied from an image block or read_image result. Do not omit referenceImages or fall back to new image generation."
    })
}
pub fn references(request: &Value, messages: &[Value]) -> Result<Vec<Value>, Failure> {
    let list = request
        .as_array()
        .filter(|v| (1..=5).contains(&v.len()))
        .ok_or_else(|| Failure::invalid("referenceImages must contain between 1 and 5 images; omit it to generate a new image"))?;
    let mut ids = HashMap::new();
    let mut paths = HashMap::new();
    let mut calls = HashMap::new();
    for message in messages {
        let Some(blocks) = message["content"].as_array() else {
            continue;
        };
        if message["role"] == "assistant" {
            for b in blocks {
                if b["type"] != "tool-call" || b["name"] != "read_image" {
                    continue;
                }
                let Some(call) = b["id"].as_str() else {
                    continue;
                };
                let args = &b["arguments"];
                let parsed = args
                    .as_str()
                    .and_then(|s| serde_json::from_str::<Value>(s).ok());
                if let Some(path) = parsed.as_ref().unwrap_or(args)["file_path"].as_str() {
                    calls.insert(call, path.to_owned());
                    paths.insert(path.to_owned(), (call, None));
                }
            }
            continue;
        }
        if !matches!(message["role"].as_str(), Some("user" | "tool")) || message["isError"] == true
        {
            continue;
        }
        let mut first = None;
        // `read_image` shows the full path it opened; that name works too.
        let shown = blocks.iter().find_map(|block| {
            let (path, rest) = block["text"].as_str()?.strip_prefix("<path>")?.split_once("</path>")?;
            let rest = rest.strip_prefix('\r').unwrap_or(rest);
            (!path.is_empty()
                && !path.contains(['\r', '\n'])
                && rest.starts_with("\n<type>image</type>"))
            .then(|| path.to_owned())
        });
        for block in blocks {
            if block["type"] != "image" {
                continue;
            }
            let reference = &block["attachment"];
            let Some(key) = reference["attachmentId"]
                .as_str()
                .and_then(normalized)
            else {
                continue;
            };
            first.get_or_insert(key.clone());
            ids.insert(key, reference);
        }
        if message["role"] == "tool"
            && let Some(call) = message["toolCallId"]
                .as_str()
                .or_else(|| message.pointer("/source/callId")?.as_str())
            && let Some(path) = calls.get(call)
            && let Some((latest, selected)) = paths.get_mut(path)
            && *latest == call
        {
            *selected = first.clone();
            if let Some(shown) = shown
                && first.is_some()
            {
                paths.insert(shown, (call, first));
            }
        }
    }
    let mut used = HashSet::new();
    list.iter()
        .map(|entry| {
            let key = match (entry.get("attachmentId"), entry.get("filePath")) {
                (Some(_), Some(_)) => {
                    return Err(Failure::invalid(
                        "Choose either filePath or attachmentId for each reference image",
                    ));
                }
                (id, None) => {
                    let id = id.and_then(Value::as_str).unwrap_or_default();
                    normalized(id).ok_or_else(|| invalid_id(id))?
                }
                (None, Some(path)) => path
                    .as_str()
                    .and_then(|path| paths.get(path)?.1.clone())
                    .ok_or_else(|| Failure::new(Fault::Denied, "Call read_image on the selected local file first, then pass the exact file_path from that call as filePath"))?,
            };
            if !used.insert(key.clone()) {
                return Err(Failure::invalid("referenceImages must not contain duplicates"));
            }
            ids.get(&key).copied().cloned().ok_or_else(|| Failure::new(Fault::Denied, "The selected image attachment cannot be found in the current session. Call read_image on the intended image and retry with its returned reference. Do not omit referenceImages or substitute another image."))
        })
        .collect()
}
pub fn encode(media: &str, data: &[u8]) -> Value {
    json!({"image_url":format!("data:{media};base64,{}",STANDARD.encode(data))})
}
pub fn animation(gif: &Value, body: &mut Value) -> Result<(), Failure> {
    let invalid = || Failure::invalid("Invalid animated GIF options");
    for (k, v) in gif.as_object().ok_or_else(invalid)? {
        match k.as_str() {
            "frameCount" if matches!(v.as_u64(), Some(2..=16)) => body["frame_count"] = v.clone(),
            "frameDurationMs" if matches!(v.as_u64(), Some(20..=655350)) => {
                body["frame_duration_ms"] = v.clone()
            }
            _ => return Err(invalid()),
        }
    }
    body["output_format"] = json!("gif");
    Ok(())
}
pub fn gif_dimensions(data: &[u8]) -> Result<(u16, u16), Fault> {
    if data.len() < 14 || !(data.starts_with(b"GIF89a") || data.starts_with(b"GIF87a")) {
        return Err(Fault::Malformed);
    }
    let word = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]);
    let (w, h) = (word(6), word(8));
    if w == 0 || h == 0 || u32::from(w) * u32::from(h) > 8294400 {
        return Err(Fault::Malformed);
    }
    let table = |flags: u8| -> usize {
        if flags & 128 == 0 {
            0
        } else {
            6 << (flags & 7)
        }
    };
    let mut pos = 13 + table(data[10]);
    let mut frames = 0;
    while let Some(&kind) = data.get(pos) {
        pos += 1;
        match kind {
            0x3b if pos == data.len() && frames > 1 => return Ok((w, h)),
            0x21 => pos += 1,
            0x2c if pos + 9 < data.len() && frames < 16 => {
                if !(1..=w).contains(&word(pos + 4)) || !(1..=h).contains(&word(pos + 6)) {
                    break;
                }
                pos += 10 + table(data[pos + 8]);
                frames += 1;
            }
            _ => break,
        }
        loop {
            let n = *data.get(pos).ok_or(Fault::Malformed)? as usize;
            pos += 1 + n;
            if n == 0 {
                break;
            }
        }
    }
    Err(Fault::Malformed)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn latest_read_and_ownership() -> Result<(), Failure> {
        let id = "a".repeat(64);
        let call = |key: &str| json!({"role":"assistant","content":[{"type":"tool-call","name":"read_image","id":key,"arguments":{"file_path":"/a"}}]});
        let mut messages = vec![
            call("one"),
            json!({"role":"tool","toolCallId":"one","content":[{"type":"image","attachment":{"attachmentId":format!("sha256:{id}"),"width":12}}]}),
        ];
        let path = json!([{"filePath":"/a"}]);
        assert_eq!(references(&path, &messages)?[0]["width"], 12);
        // The full path the tool printed names the same picture.
        let mut printed = messages.clone();
        printed[1]["content"]
            .as_array_mut()
            .ok_or_else(|| Failure::invalid("no content"))?
            .insert(0, json!({"type":"text","text":"<path>/full/a</path>\n<type>image</type>"}));
        let full = json!([{"filePath":"/full/a"}]);
        assert_eq!(references(&full, &printed)?[0]["width"], 12);
        assert!(references(&full, &messages).is_err());
        assert!(references(&json!([{"filePath":"/a"},{"attachmentId":id}]), &messages).is_err());
        assert!(references(&json!([{"attachmentId":id}]), &[]).is_err());
        messages.push(call("two"));
        assert!(references(&path, &messages).is_err());
        assert_eq!(
            references(&json!([{"attachmentId":id,"width":100}]), &messages)?[0]["width"],
            12
        );
        Ok(())
    }
    #[test]
    fn animation_requires_multiple_complete_frames() -> Result<(), Failure> {
        let mut body = json!({});
        assert!(animation(&json!({"frameCount":17}), &mut body).is_err());
        animation(&json!({"frameCount":2}), &mut body)?;
        assert_eq!(body["frame_count"], 2);
        let mut bytes = b"GIF89a\x01\0\x01\0\0\0\0".to_vec();
        let frame = [44, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 68, 1, 0];
        bytes.extend(frame);
        bytes.push(59);
        assert!(gif_dimensions(&bytes).is_err());
        bytes.pop();
        bytes.extend(frame);
        bytes.push(59);
        assert_eq!(gif_dimensions(&bytes)?, (1, 1));
        for end in 0..bytes.len() {
            assert!(gif_dimensions(&bytes[..end]).is_err());
        }
        Ok(())
    }
}
