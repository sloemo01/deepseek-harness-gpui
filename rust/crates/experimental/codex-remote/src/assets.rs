//! Pictures of a conversation in the account's own file store, where its phone
//! app can load them. What was uploaded is remembered by its content, per
//! account; no address or token is saved.
use crate::{
    relay::{BASE, Net, Request},
    rpc::digest,
    turns::Asset,
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::Mutex as AsyncMutex;
use url::Url;

const LARGEST: usize = 8 * 1024 * 1024;
const KEPT: usize = 128;
const DEADLINE: Duration = Duration::from_secs(30);
const TRIES: usize = 8;
const PAUSE: Duration = Duration::from_millis(250);
/// An address that runs out sooner than this is asked for again.
const FRESH: chrono::Duration = chrono::Duration::seconds(60);

#[derive(Debug, PartialEq)]
enum Failure {
    /// The store no longer has the file.
    Gone,
    Other(&'static str),
}

pub struct Assets {
    net: Arc<dyn Net>,
    file: PathBuf,
    /// `{account hash: [{hash, fileId, bytes, mediaType}]}`, oldest first.
    held: Mutex<Option<HashMap<String, Vec<Value>>>>,
    /// One picture is uploaded once, however many ask for it.
    flights: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
}

fn is_file(id: &str) -> bool {
    let rest = id.strip_prefix("file-").or_else(|| id.strip_prefix("file_"));
    rest.is_some_and(|rest| (1..=200).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
}
fn suits(media: &str, data: &[u8]) -> bool {
    let size = |at: usize| data.get(at..at + 4).is_some_and(|bytes| bytes != [0; 4]);
    (1..=LARGEST).contains(&data.len())
        && crate::uploads::media_type(data) == Some(media)
        && (media == "image/jpeg" || media == "image/png" && size(16) && size(20))
}
/// An address the store signed, and only on the hosts it uses.
fn signed(value: &Value) -> Result<Url, Failure> {
    let refuse = Failure::Other("untrusted storage address");
    let Some(url) = value.as_str().and_then(|text| Url::parse(text).ok()) else { return Err(refuse) };
    let host = url.host_str().unwrap_or("");
    let known = [".blob.core.windows.net", ".oaiusercontent.com", ".openai.com"].iter().any(|end| host.ends_with(end));
    let plain = url.username().is_empty() && url.password().is_none() && url.port_or_known_default() == Some(443);
    if url.scheme() == "https" && known && plain { Ok(url) } else { Err(refuse) }
}
fn lasts(url: &Url) -> bool {
    let end = url.query_pairs().find(|(key, _)| key == "se").and_then(|(_, at)| chrono::DateTime::parse_from_rfc3339(&at).ok());
    end.is_none_or(|end| end.to_utc() - chrono::Utc::now() > FRESH)
}

impl Assets {
    pub fn new(net: Arc<dyn Net>, file: PathBuf) -> Self {
        Self { net, file, held: Mutex::default(), flights: Mutex::default() }
    }
    fn with<T>(&self, use_it: impl FnOnce(&mut HashMap<String, Vec<Value>>) -> T) -> T {
        let mut held = self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        use_it(held.get_or_insert_with(|| {
            let value = std::fs::read(&self.file).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
            let accounts = value.as_ref().filter(|value| value["version"] == 1).and_then(|value| value["accounts"].as_array());
            let accounts = accounts.into_iter().flatten().filter_map(|entry| {
                let images = entry["images"].as_array()?.iter();
                let images = images.filter(|image| image["hash"].is_string() && image["fileId"].as_str().is_some_and(is_file));
                Some((entry["account"].as_str()?.to_owned(), images.cloned().collect()))
            });
            accounts.collect()
        }))
    }
    fn save(&self) {
        let accounts = self.with(|held| {
            held.iter().map(|(account, images)| json!({ "account": account, "images": images })).collect::<Vec<_>>()
        });
        let written = || {
            std::fs::create_dir_all(self.file.parent()?).ok()?;
            let temporary = self.file.with_extension("tmp");
            std::fs::write(&temporary, json!({ "version": 1, "accounts": accounts }).to_string()).ok()?;
            std::fs::rename(temporary, &self.file).ok()
        };
        if written().is_none() {
            crate::rpc::warn("could not save the uploaded pictures", Value::Null);
        }
    }

    /// Where the account can load this picture, uploading it when it is new.
    /// `None` leaves the picture to be sent in the conversation itself.
    pub async fn publish(&self, media: &str, data: &[u8]) -> Option<Asset> {
        if !suits(media, data) {
            return None;
        }
        match tokio::time::timeout(DEADLINE, self.publish_now(media, data)).await {
            Ok(Ok(asset)) => Some(asset),
            Ok(Err(Failure::Other(code))) => {
                crate::rpc::warn("image publication unavailable", json!({ "code": code }));
                None
            }
            _ => None,
        }
    }
    async fn publish_now(&self, media: &str, data: &[u8]) -> Result<Asset, Failure> {
        let credentials = self.net.credentials().await.ok_or(Failure::Other("not-signed-in"))?;
        let headers = vec![
            ("authorization", format!("Bearer {}", credentials.access)),
            ("chatgpt-account-id", credentials.account.clone()),
        ];
        let (owner, hash) = (digest(&credentials.account), digest(data));
        let flight = self.flights.lock().unwrap().entry(format!("{owner}:{hash}")).or_default().clone();
        let _alone = flight.lock().await;
        let held = self.with(|held| {
            let image = held.get(&owner)?.iter().find(|image| image["hash"] == hash)?;
            image["fileId"].as_str().map(str::to_owned)
        });
        if let Some(file) = held {
            match self.finalize(&headers, &file).await {
                Err(Failure::Gone) => {}
                done => return done.map(|url| Asset { file, url }),
            }
        }
        let name = format!("dsh-image-{}.{}", &hash[..16], if media == "image/png" { "png" } else { "jpg" });
        let body = json!({ "file_name": name, "file_size": data.len(), "use_case": "codex" });
        let made = self.api(&headers, "files", body).await?;
        let file = made["file_id"].as_str().filter(|id| is_file(id)).ok_or(Failure::Other("invalid file"))?.to_owned();
        let target = signed(&made["upload_url"])?;
        let kind = vec![("x-ms-blob-type", "BlockBlob".into()), ("content-type", media.to_owned())];
        match self.net.upload(target, kind, data.to_vec()).await {
            Ok(status) if (200..300).contains(&status) => {}
            _ => return Err(Failure::Other("upload")),
        }
        let url = self.finalize(&headers, &file).await?;
        self.with(|held| {
            let images = held.entry(owner).or_default();
            images.retain(|image| image["hash"] != hash);
            images.push(json!({ "hash": hash, "fileId": file, "bytes": data.len(), "mediaType": media }));
            let over = images.len().saturating_sub(KEPT);
            images.drain(..over);
        });
        self.save();
        Ok(Asset { file, url })
    }
    async fn api(&self, headers: &[(&'static str, String)], path: &str, body: Value) -> Result<Value, Failure> {
        let url = Url::parse(BASE).and_then(|base| base.join(path)).map_err(|_| Failure::Other("address"))?;
        let request = Request { method: "POST", url, headers: headers.to_vec(), body: Some(body) };
        match self.net.request(request).await {
            Ok(answer) if (200..300).contains(&answer.status) => Ok(answer.body),
            Ok(answer) if matches!(answer.status, 404 | 410) => Err(Failure::Gone),
            _ => Err(Failure::Other("request")),
        }
    }
    /// Close an upload. Asked again for a finished one, the store gives a fresh
    /// address that the phone can load without the account's sign-in.
    async fn finalize(&self, headers: &[(&'static str, String)], file: &str) -> Result<String, Failure> {
        for attempt in 0..TRIES {
            if attempt > 0 {
                tokio::time::sleep(PAUSE).await;
            }
            let done = self.api(headers, &format!("files/{file}/uploaded"), json!({})).await?;
            if done["status"] == "success" {
                let url = signed(&done["download_url"])?;
                if lasts(&url) {
                    return Ok(url.into());
                }
            } else if done["status"] != "retry" {
                break;
            }
        }
        Err(Failure::Other("finalize"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relay::{Credentials, Refusal, Response, Socket};
    use async_trait::async_trait;

    const STORE: &str = "https://x.blob.core.windows.net/f";
    #[derive(Default)]
    struct Store {
        log: Mutex<Vec<String>>,
        statuses: Mutex<Vec<(u16, Value)>>,
        upload_to: Option<&'static str>,
    }
    #[async_trait]
    impl Net for Store {
        async fn credentials(&self) -> Option<Credentials> {
            Some(Credentials { access: "tok".into(), account: "acct".into() })
        }
        async fn request(&self, request: Request) -> Result<Response, String> {
            tokio::time::sleep(Duration::from_millis(1)).await;
            let path = request.url.path().trim_start_matches("/backend-api/").to_owned();
            self.log.lock().unwrap().push(path.clone());
            let (status, body) = if path == "files" {
                assert_eq!(request.body.unwrap()["use_case"], "codex");
                (200, json!({ "file_id": "file-1", "upload_url": self.upload_to.unwrap_or(STORE) }))
            } else {
                let next = self.statuses.lock().unwrap().pop();
                next.unwrap_or((200, json!({ "status": "success", "download_url": format!("{STORE}?sig=secret") })))
            };
            Ok(Response { status, body, ..Response::default() })
        }
        async fn connect(&self, _: Url, _: Vec<(&'static str, String)>) -> Result<Socket, Refusal> {
            unreachable!()
        }
        async fn upload(&self, url: Url, headers: Vec<(&'static str, String)>, _: Vec<u8>) -> Result<u16, String> {
            assert!(!headers.iter().any(|(name, _)| *name == "authorization"));
            self.log.lock().unwrap().push(format!("put {}", url.host_str().unwrap()));
            Ok(201)
        }
    }
    fn png(tail: u8) -> Vec<u8> {
        [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01".as_slice(), &[tail]].concat()
    }
    #[tokio::test(start_paused = true)]
    async fn a_picture_is_uploaded_once_and_its_address_renewed() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("state/images.json");
        let net = Arc::new(Store::default());
        net.statuses.lock().unwrap().push((200, json!({ "status": "retry" })));
        let assets = Assets::new(net.clone(), file.clone());
        let data = png(0);
        let (one, two) = tokio::join!(assets.publish("image/png", &data), assets.publish("image/png", &data));
        assert_eq!((one.as_ref().map(|asset| asset.file.as_str()), &one), (Some("file-1"), &two));
        let log = std::mem::take(&mut *net.log.lock().unwrap());
        assert_eq!(log, ["files", "put x.blob.core.windows.net", "files/file-1/uploaded", "files/file-1/uploaded", "files/file-1/uploaded"]);
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(!saved.contains("secret") && !saved.contains("acct") && !saved.contains("tok"), "{saved}");
        let again = Assets::new(net.clone(), file);
        assert!(again.publish("image/png", &data).await.is_some());
        assert_eq!(std::mem::take(&mut *net.log.lock().unwrap()), ["files/file-1/uploaded"]);
        // The store has forgotten it: it is uploaded anew.
        net.statuses.lock().unwrap().push((404, Value::Null));
        assert!(again.publish("image/png", &data).await.is_some());
        assert_eq!(net.log.lock().unwrap().len(), 4);
    }
    #[tokio::test(start_paused = true)]
    async fn only_pictures_go_out_and_only_to_the_store() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("images.json");
        let net = Arc::new(Store { upload_to: Some("https://evil.example/f"), ..Store::default() });
        let assets = Assets::new(net.clone(), file);
        assert!(assets.publish("image/jpeg", &png(0)).await.is_none());
        assert!(assets.publish("image/png", b"text").await.is_none());
        assert!(net.log.lock().unwrap().is_empty());
        assert!(assets.publish("image/png", &png(0)).await.is_none());
        assert_eq!(*net.log.lock().unwrap(), ["files"], "nothing was sent to the other address");
        for bad in ["http://x.openai.com/f", "https://openai.com.evil.org/", "https://u:p@x.openai.com/", "https://x.openai.com:444/", "?"] {
            assert!(signed(&json!(bad)).is_err(), "{bad}");
        }
        let at = |minutes| Url::parse(&format!("{STORE}?se={}", (chrono::Utc::now() + chrono::Duration::minutes(minutes)).format("%Y-%m-%dT%H:%M:%SZ"))).unwrap();
        assert!(lasts(&at(5)) && !lasts(&at(0)));
    }
}
