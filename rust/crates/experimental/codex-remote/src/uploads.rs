//! Pictures a phone sends ahead of its message, held in memory until used.
use crate::rpc::Fault;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use tokio::time::Instant;

const IMAGE: usize = 20 * 1024 * 1024;
const STAGED: usize = 80 * 1024 * 1024;
const COUNT: usize = 32;
const KEEP: Duration = Duration::from_secs(5 * 60);
const SWEEP: Duration = Duration::from_secs(30);

struct Entry {
    data: Vec<u8>,
    media: &'static str,
    created: i64,
    at: Instant,
}
#[derive(Default)]
struct Staged {
    entries: HashMap<(String, String), Entry>,
    sweeping: bool,
}
impl Staged {
    fn prune(&mut self) {
        self.entries.retain(|_, entry| entry.at.elapsed() < KEEP);
    }
}
#[derive(Clone, Default)]
pub struct Uploads(Arc<Mutex<Staged>>);

/// The path is only a name for the upload; no file is ever opened with it.
fn name(path: &str) -> Option<String> {
    if path.len() > 4096 || path.chars().any(|c| c < ' ') {
        return None;
    }
    let bytes = path.as_bytes();
    let windows = bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/');
    let text = if windows { path.replace('\\', "/").to_lowercase() } else { path.to_owned() };
    if !(windows || text.starts_with('/')) || text.split('/').any(|part| part == "..") {
        return None;
    }
    Some(text.split('/').filter(|part| !part.is_empty() && *part != ".").collect::<Vec<_>>().join("/"))
}

pub fn media_type(data: &[u8]) -> Option<&'static str> {
    let at = |from: usize, text: &[u8]| data.get(from..from + text.len()) == Some(text);
    if data.len() >= 24 && at(0, b"\x89PNG\r\n\x1a\n") && at(12, b"IHDR") {
        Some("image/png")
    } else if data.len() >= 4 && at(0, &[255, 216, 255]) && data.ends_with(&[255, 217]) {
        Some("image/jpeg")
    } else if data.len() >= 14 && (at(0, b"GIF87a") || at(0, b"GIF89a")) {
        Some("image/gif")
    } else if data.len() >= 20 && at(0, b"RIFF") && at(8, b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

impl Uploads {
    fn state(&self) -> MutexGuard<'_, Staged> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
    fn key(client: Option<&str>, path: &Value) -> Option<(String, String)> {
        let client = client.filter(|client| !client.is_empty())?;
        Some((client.into(), name(path.as_str()?)?))
    }
    pub fn write(&self, client: Option<&str>, params: &Value) -> Result<(), Fault> {
        let key = Self::key(client, &params["path"])
            .ok_or_else(|| Fault::invalid("An absolute image upload path is required"))?;
        let data = params["dataBase64"]
            .as_str()
            .filter(|text| !text.is_empty() && text.len() <= IMAGE.div_ceil(3) * 4)
            .and_then(|text| STANDARD.decode(text).ok())
            .filter(|data| data.len() <= IMAGE)
            .ok_or_else(|| Fault::invalid("The phone image must contain valid base64 and be at most 20 MiB"))?;
        let media =
            media_type(&data).ok_or_else(|| Fault::invalid("The phone image must be PNG, JPEG, GIF or WebP"))?;
        let mut state = self.state();
        state.prune();
        let others = state.entries.iter().filter(|(held, _)| **held != key);
        let (count, bytes) = others.fold((0, 0), |(count, bytes), (_, entry)| (count + 1, bytes + entry.data.len()));
        if count >= COUNT || bytes + data.len() > STAGED {
            return Err(Fault::invalid(
                "Too many images are waiting for upload. Try again after the previous uploads expire.",
            ));
        }
        let created = chrono::Utc::now().timestamp_millis();
        state.entries.insert(key, Entry { data, media, created, at: Instant::now() });
        if !std::mem::replace(&mut state.sweeping, true) {
            let held = Arc::downgrade(&self.0);
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(SWEEP).await;
                    let Some(held) = held.upgrade() else { return };
                    let mut state = held.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    state.prune();
                    if state.entries.is_empty() {
                        state.sweeping = false;
                        return;
                    }
                }
            });
        }
        Ok(())
    }
    fn with<T>(&self, client: Option<&str>, path: &Value, read: impl FnOnce(&Entry) -> T) -> Option<T> {
        let mut state = self.state();
        state.prune();
        state.entries.get(&Self::key(client, path)?).map(read)
    }
    fn need<T>(&self, client: Option<&str>, path: &Value, read: impl FnOnce(&Entry) -> T) -> Result<T, Fault> {
        self.with(client, path, read)
            .ok_or_else(|| Fault::invalid("The phone image upload is missing or expired. Attach it again."))
    }
    pub fn read(&self, client: Option<&str>, path: &Value) -> Result<Value, Fault> {
        self.need(client, path, |entry| json!({ "dataBase64": STANDARD.encode(&entry.data) }))
    }
    /// The upload as an input part a message can carry.
    pub fn image(&self, client: Option<&str>, path: &Value) -> Result<Value, Fault> {
        self.need(client, path, |entry| {
            json!({ "type": "image", "url": format!("data:{};base64,{}", entry.media, STANDARD.encode(&entry.data)) })
        })
    }
    pub fn metadata(&self, client: Option<&str>, path: &Value) -> Option<Value> {
        self.with(client, path, |entry| {
            json!({ "isDirectory": false, "isFile": true, "isSymlink": false, "createdAtMs": entry.created, "modifiedAtMs": entry.created })
        })
    }
    pub fn clear(&self) {
        self.state().entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn png(size: usize) -> String {
        let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        data.resize(size.max(24), 1);
        STANDARD.encode(data)
    }
    #[tokio::test(start_paused = true)]
    async fn an_upload_belongs_to_its_phone_and_expires() {
        let uploads = Uploads::default();
        let write = |client, path: &str, data: &str| uploads.write(client, &json!({"path": path, "dataBase64": data}));
        write(Some("a"), "/tmp/./x.png", &png(30)).unwrap();
        let path = json!("/tmp/x.png");
        assert!(uploads.image(Some("a"), &path).unwrap()["url"].as_str().unwrap().starts_with("data:image/png;base64,"));
        assert_eq!(uploads.metadata(Some("a"), &path).unwrap()["isFile"], true);
        for other in [Some("b"), None] {
            assert!(uploads.read(other, &path).unwrap_err().message().contains("Attach it again"));
        }
        for (client, path, data) in [
            (None, "/x", png(30)),
            (Some("a"), "relative", png(30)),
            (Some("a"), "/a/../b", png(30)),
            (Some("a"), "/x", "!!".into()),
            (Some("a"), "/x", STANDARD.encode("text")),
        ] {
            assert!(write(client, path, &data).is_err(), "{path}");
        }
        write(Some("a"), "C:\\Photos\\X.png", &png(30)).unwrap();
        assert!(uploads.read(Some("a"), &json!("c:/photos/x.PNG")).is_ok());
        tokio::time::advance(KEEP).await;
        assert!(uploads.read(Some("a"), &path).is_err());
        tokio::time::sleep(SWEEP).await;
        assert!(uploads.state().entries.is_empty());
    }
    #[tokio::test]
    async fn waiting_uploads_are_bounded() {
        let uploads = Uploads::default();
        let write = |at: usize, data: &str| uploads.write(Some("a"), &json!({"path": format!("/{at}"), "dataBase64": data}));
        (0..COUNT).for_each(|at| write(at, &png(30)).unwrap());
        assert!(write(COUNT, &png(30)).unwrap_err().message().contains("Too many"));
        write(0, &png(40)).unwrap();
        uploads.clear();
        let large = png(19 * 1024 * 1024);
        (0..4).for_each(|at| write(at, &large).unwrap());
        assert!(write(4, &large).is_err());
    }
}
