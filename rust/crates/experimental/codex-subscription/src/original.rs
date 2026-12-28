//! Private originals (image-original-store.js:9–55, image-original-contract.js:1–41).
//! Keys come from the host, never the prompt. Preview attachments are independent.
use crate::tools::{Fault, asset_id};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn private(path: &Path, dir: bool) -> Result<(), Fault> {
    let m = fs::symlink_metadata(path).map_err(|_| Fault::Denied)?;
    if (dir && !m.is_dir()) || (!dir && !m.is_file()) {
        return Err(Fault::Denied);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if m.mode() & 0o077 != 0 || (!dir && m.nlink() != 1) {
            return Err(Fault::Denied);
        }
    }
    Ok(())
}
fn folder(root: &Path, owner: &str, create: bool) -> Result<PathBuf, Fault> {
    if owner.is_empty() || owner.len() > 512 {
        return Err(Fault::Invalid);
    }
    let mut path = root.to_owned();
    for name in ["codex-image-originals-v1", &digest(owner.as_bytes())] {
        path.push(name);
        if create {
            let mut b = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                b.mode(0o700);
            }
            if let Err(e) = b.create(&path) {
                if e.kind() != std::io::ErrorKind::AlreadyExists {
                    return Err(Fault::Service);
                }
            }
        }
        private(&path, true)?;
    }
    Ok(path)
}
fn metadata(id: &str, data: &[u8]) -> Result<Value, Fault> {
    if data.starts_with(b"GIF") && data.len() <= 48 * 1024 * 1024 {
        let (w, h) = crate::images::gif_dimensions(data)?;
        return Ok(
            json!({"assetId":id,"mediaType":"image/gif","bytes":data.len(),"width":w,"height":h,"sha256":digest(data),"name":"codex-generated-original.gif"}),
        );
    }
    if data.len() > 48 * 1024 * 1024
        || !data.starts_with(b"\x89PNG\r\n\x1a\n")
        || data.get(12..16) != Some(b"IHDR")
    {
        return Err(Fault::Malformed);
    }
    let dim = |offset| {
        data.get(offset..offset + 4)
            .and_then(|v| v.try_into().ok())
            .map(u32::from_be_bytes)
            .filter(|n| *n > 0)
            .ok_or(Fault::Malformed)
    };
    Ok(
        json!({"assetId":id,"mediaType":"image/png","bytes":data.len(),"width":dim(16)?,"height":dim(20)?,"sha256":digest(data),"name":"codex-generated-original.png"}),
    )
}
/// Caller validates the complete image through the canonical attachment service before saving.
pub fn save(root: &Path, owner: &str, data: &[u8]) -> Result<Value, Fault> {
    let id = asset_id();
    let record = metadata(&id, data)?;
    let path = folder(root, owner, true)?.join(&id);
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path).map_err(|_| Fault::Service)?;
    file.write_all(data)
        .and_then(|_| file.sync_all())
        .map_err(|_| Fault::Service)?;
    Ok(record)
}
/// Where a saved original is on this host.
pub fn path(root: &Path, owner: &str, record: &Value) -> Result<PathBuf, Fault> {
    let id = record["assetId"].as_str().ok_or(Fault::Invalid)?;
    Ok(folder(root, owner, false)?.join(id))
}
/// Only the exact reference from the owning session's logged tool result is accepted.
pub fn read(root: &Path, owner: &str, logged: &Value, requested: &Value) -> Result<Vec<u8>, Fault> {
    if logged != requested {
        return Err(Fault::Denied);
    }
    let id = logged["assetId"].as_str().ok_or(Fault::Invalid)?;
    if id.len() != 36
        || !id.starts_with("img_")
        || !id[4..]
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    {
        return Err(Fault::Invalid);
    }
    let own = folder(root, owner, false).map(|dir| dir.join(id));
    let path = match own {
        Ok(path) if path.exists() => path,
        // A fork copies the logged result, not the file. The digest below still
        // has to match what was logged (image-original-contract.js:48–70).
        _ => fs::read_dir(root.join("codex-image-originals-v1"))
            .map_err(|_| Fault::Denied)?
            .filter_map(|entry| Some(entry.ok()?.path().join(id)))
            .find(|path| path.exists())
            .ok_or(Fault::Denied)?,
    };
    private(&path, false)?;
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(48 * 1024 * 1024 + 1).read_to_end(&mut bytes))
        .map_err(|_| Fault::Denied)?;
    // Older records were named after their id.
    let mut found = metadata(id, &bytes)?;
    found["name"] = logged["name"].clone();
    if found != *logged {
        return Err(Fault::Denied);
    }
    Ok(bytes)
}
/// original-image-download.js:20–44. Every chunk is authenticated against the logged digest.
pub fn chunk(root: &Path, owner: &str, logged: &Value, offset: usize) -> Result<Value, Fault> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    const CHUNK: usize = 4 * 1024 * 1024;
    if offset >= 48 * 1024 * 1024 || offset % CHUNK != 0 {
        return Err(Fault::Invalid);
    }
    let data = read(root, owner, logged, logged)?;
    if offset >= data.len() {
        return Err(Fault::Invalid);
    }
    let end = (offset + CHUNK).min(data.len());
    Ok(
        json!({"ref":logged,"offset":offset,"encoded":STANDARD.encode(&data[offset..end]),"done":end==data.len()}),
    )
}
#[test]
fn the_logged_digest_is_required() -> Result<(), Fault> {
    let root = std::env::temp_dir().join(asset_id());
    fs::create_dir(&root).map_err(|_| Fault::Service)?;
    let bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01";
    let r = save(&root, "one", bytes)?;
    assert_eq!(chunk(&root, "one", &r, 0)?["done"], true);
    assert_eq!(chunk(&root, "one", &r, 1), Err(Fault::Invalid));
    // A fork logs the same result under its own id.
    assert_eq!(chunk(&root, "fork", &r, 0)?["done"], true);
    assert_eq!(read(&root, "one", &r, &r)?, bytes);
    let mut old = r.clone();
    old["name"] = json!("img_old.png");
    assert_eq!(read(&root, "one", &old, &old)?, bytes);
    let mut fake = r.clone();
    fake["sha256"] = json!("forged");
    assert!(read(&root, "one", &r, &fake).is_err());
    assert!(read(&root, "one", &fake, &fake).is_err());
    Ok(())
}
