//! Folders and model names the phone may ask about.
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// A folder the phone named, only when it is an existing absolute folder here.
pub fn local_folder(value: &str) -> Option<&Path> {
    let path = Path::new(value);
    (path.is_absolute() && path.is_dir()).then_some(path)
}

pub fn same_path(left: &str, right: &str) -> bool {
    fn real(value: &str) -> PathBuf {
        fs::canonicalize(value).unwrap_or_else(|_| Path::new(value).components().collect())
    }
    !left.is_empty() && !right.is_empty() && real(left) == real(right)
}

fn millis(time: std::io::Result<SystemTime>) -> i64 {
    time.map_or(0, |time| DateTime::<Utc>::from(time).timestamp_millis())
}

/// Facts about a real file or folder, for the phone's folder picker.
pub fn metadata(value: &str) -> Option<Value> {
    if !Path::new(value).is_absolute() {
        return None;
    }
    let found = fs::metadata(value).ok()?;
    Some(json!({
        "isDirectory": found.is_dir(), "isFile": found.is_file(), "isSymlink": false,
        "createdAtMs": millis(found.created()), "modifiedAtMs": millis(found.modified()),
    }))
}

/// Names inside a real folder, folders first and hidden ones left out.
pub fn read_folder(value: &str) -> Vec<Value> {
    let Some(entries) = local_folder(value).and_then(|folder| fs::read_dir(folder).ok()) else { return vec![] };
    let mut names: Vec<(bool, String)> = entries
        .flatten()
        .filter_map(|entry| {
            let (kind, name) = (entry.file_type().ok()?, entry.file_name().to_string_lossy().into_owned());
            (!name.starts_with('.') && (kind.is_dir() || kind.is_file())).then_some((kind.is_dir(), name))
        })
        .collect();
    names.sort_by_cached_key(|(folder, name)| (!folder, name.to_lowercase(), name.clone()));
    names.truncate(500);
    names
        .into_iter()
        .map(|(folder, name)| json!({ "fileName": name, "isDirectory": folder, "isFile": !folder }))
        .collect()
}

fn squeeze(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if !c.is_whitespace() {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out
}

/// Where `term` first appears in `text`: a short passage around it and the
/// match's UTF-16 range inside that passage.
pub fn occurrence(text: &str, term: &str, radius: usize) -> Option<Value> {
    let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
    let (all, hay, needle) = (units(text), units(&text.to_lowercase()), units(&term.to_lowercase()));
    if needle.is_empty() {
        return None;
    }
    let at = hay.windows(needle.len()).position(|part| part == needle)?.min(all.len());
    let (start, end) = (at.saturating_sub(radius), all.len().min(at + needle.len() + radius));
    let part = |from: usize, to: usize| squeeze(&String::from_utf16_lossy(&all[from.min(to)..to]));
    let snippet =
        format!("{}{}{}", if start > 0 { "…" } else { "" }, part(start, end), if end < all.len() { "…" } else { "" });
    let from = usize::from(start > 0) + part(start, at).encode_utf16().count();
    let length = part(at, all.len().min(at + needle.len())).encode_utf16().count();
    Some(json!({ "snippet": snippet, "snippetMatchRange": { "start": from, "end": from + length } }))
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
fn decode(text: &str) -> Option<String> {
    let (bytes, mut out, mut at) = (text.as_bytes(), Vec::new(), 0);
    while at < bytes.len() {
        if bytes[at] == b'%' {
            out.push(u8::from_str_radix(text.get(at + 1..at + 3)?, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// A model's name on the phone, whose one picker holds every DSH provider.
pub fn model_key(provider: &str, model: &str) -> String {
    format!("{}/{}", encode(provider), encode(model))
}
pub fn parse_model_key(value: &str) -> Option<(String, String)> {
    let (provider, model) = value.split_once('/').filter(|(provider, _)| !provider.is_empty())?;
    Some((decode(provider)?, decode(model)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn model_keys_keep_provider_and_model_apart() {
        assert_eq!(model_key("my provider", "a/b:é"), "my%20provider/a%2Fb%3A%C3%A9");
        assert_eq!(parse_model_key("my%20provider/a%2Fb%3A%C3%A9"), Some(("my provider".into(), "a/b:é".into())));
        for bad in ["", "/x", "model", "p/%zz"] {
            assert_eq!(parse_model_key(bad), None, "{bad}");
        }
    }
    #[test]
    fn a_passage_marks_where_its_term_is() {
        let text = format!("{} Needle\n\n here {}", "x".repeat(100), "y".repeat(100));
        let found = occurrence(&text, "needle", 10).unwrap();
        let snippet: Vec<u16> = found["snippet"].as_str().unwrap().encode_utf16().collect();
        let range = &found["snippetMatchRange"];
        let (start, end) = (range["start"].as_u64().unwrap() as usize, range["end"].as_u64().unwrap() as usize);
        assert_eq!(String::from_utf16(&snippet[start..end]).unwrap(), "Needle");
        assert!(found["snippet"].as_str().unwrap().starts_with('…') && found["snippet"].as_str().unwrap().ends_with('…'));
        assert_eq!(occurrence("abc", "z", 60), None);
    }
    #[test]
    fn only_real_absolute_folders_are_shown() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().to_str().unwrap();
        for name in ["b", "A"] {
            fs::create_dir(root.path().join(name)).unwrap();
        }
        for name in ["z.txt", ".hidden"] {
            fs::write(root.path().join(name), "x").unwrap();
        }
        let names: Vec<_> = read_folder(path).iter().map(|entry| entry["fileName"].clone()).collect();
        assert_eq!(names, ["A", "b", "z.txt"]);
        assert!(read_folder("/Documents/made-up").is_empty() && read_folder("relative").is_empty());
        assert!(same_path(path, &format!("{path}/")) && !same_path(path, "") && !same_path(path, "/"));
        assert_eq!(metadata(path).unwrap()["isDirectory"], true);
        assert!(metadata("relative").is_none() && metadata("/Documents/made-up").is_none());
    }
}
