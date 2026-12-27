//! File search for the phone's @-mentions: a bounded walk of a conversation
//! folder with a small fuzzy matcher.
use crate::paths::local_folder;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

const SKIP: &[&str] = &[
    "node_modules", ".git", ".hg", ".svn", "dist", "build", "target", "__pycache__", ".venv", "venv", ".next", ".cache",
    "coverage",
];
const ENTRIES: usize = 30_000;
const DEPTH: usize = 8;
const BUDGET: Duration = Duration::from_secs(2);
const RESULTS: usize = 50;

/// How well the letters of `query` appear in order in `text`, with a bonus for
/// runs, word starts and the file name, and where they are in UTF-16 units.
pub fn fuzzy(query: &str, text: &str) -> Option<(i64, Vec<usize>)> {
    let units = |text: &str| text.to_lowercase().encode_utf16().collect::<Vec<_>>();
    let (needle, hay) = (units(query), units(text));
    let length = (hay.len().min(200) / 10) as i64;
    let name = hay.iter().rposition(|unit| *unit == u16::from(b'/')).map_or(0, |at| at + 1);
    let (mut score, mut found, mut from) = (0, Vec::with_capacity(needle.len()), 0);
    for letter in needle {
        let at = from + hay.get(from..)?.iter().position(|unit| *unit == letter)?;
        score += 1;
        if found.last().is_some_and(|previous| previous + 1 == at) {
            score += 5;
        }
        if at == 0 || b"/_-. ".iter().any(|byte| hay[at - 1] == u16::from(*byte)) {
            score += 4;
        }
        if at >= name {
            score += 2;
        }
        found.push(at);
        from = at + 1;
    }
    Some((score * 10 - length, found))
}

/// The path without its `.` and `..` parts, whether or not it exists.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => drop(out.pop()),
            Component::CurDir => {}
            part => out.push(part),
        }
    }
    out
}

/// Matches for `query` under each root; a root outside `folders` is ignored.
pub fn search(roots: &[String], query: &str, folders: &[String]) -> Vec<Value> {
    let started = Instant::now();
    let folders: Vec<PathBuf> = folders.iter().map(|folder| plain(Path::new(folder))).collect();
    let (mut seen, mut found) = (0, Vec::new());
    for given in roots {
        let Some(root) = local_folder(given) else { continue };
        if !folders.iter().any(|folder| plain(root).starts_with(folder)) {
            continue;
        }
        let mut queue = VecDeque::from([(root.to_path_buf(), 0)]);
        while seen < ENTRIES && started.elapsed() < BUDGET {
            let Some((folder, depth)) = queue.pop_front() else { break };
            let Ok(entries) = std::fs::read_dir(&folder) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let Ok(kind) = entry.file_type() else { continue };
                if name.starts_with('.') && name != ".github" || !(kind.is_dir() || kind.is_file()) {
                    continue;
                }
                seen += 1;
                let place = entry.path();
                let path = place.strip_prefix(root).unwrap_or(&place).to_string_lossy().into_owned();
                let hit = if query.is_empty() { Some((0, vec![])) } else { fuzzy(query, &path) };
                if kind.is_dir() && !SKIP.contains(&name.as_str()) && depth < DEPTH {
                    queue.push_back((place, depth + 1));
                }
                if let Some((score, indices)) = hit {
                    let kind = if kind.is_dir() { "directory" } else { "file" };
                    let file = json!({ "root": given, "path": path, "match_type": kind, "file_name": name, "score": score, "indices": indices });
                    found.push((-score, path.encode_utf16().count(), file));
                }
            }
        }
    }
    found.sort_by_key(|(score, length, _)| (*score, *length));
    found.into_iter().take(RESULTS).map(|(_, _, file)| file).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_letter_counts_in_order_and_runs_count_more() {
        assert_eq!(fuzzy("zz", "src/a.js"), None);
        assert!(fuzzy("abc", "abc.js").unwrap().0 > fuzzy("abc", "a-x-b-y-c.js").unwrap().0);
        assert_eq!(fuzzy("abc", "a-b-c").unwrap().1, [0, 2, 4]);
    }
    #[test]
    fn only_conversation_folders_are_searched() {
        let root = tempfile::tempdir().unwrap();
        for folder in ["src", "node_modules", ".git"] {
            std::fs::create_dir(root.path().join(folder)).unwrap();
        }
        for file in ["src/remote-control.js", "README.md", "node_modules/remote.js", ".git/config"] {
            std::fs::write(root.path().join(file), "x").unwrap();
        }
        let path = root.path().to_str().unwrap().to_owned();
        let found = |query: &str, root: &str, folder: &str| search(&[root.into()], query, &[folder.into()]);
        let first = &found("rctl", &path, &path)[0];
        assert_eq!((&first["path"], &first["match_type"]), (&json!("src/remote-control.js"), &json!("file")));
        assert_eq!(first["indices"].as_array().unwrap().len(), 4);
        assert_eq!(found("remote", &path, &path).len(), 1);
        let parent = root.path().parent().unwrap().to_str().unwrap();
        assert!(found("readme", parent, &path).is_empty() && search(&[path.clone()], "x", &[]).is_empty());
        assert!(found("readme", &format!("{path}/.."), &path).is_empty());
    }
}
