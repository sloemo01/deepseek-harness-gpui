//! `@path` mentions in user messages (oracle `fileReferenceRule` and
//! `folderReferenceRule`) and the Host-confirmed presence that turns one into
//! a chip. A mention whose path is not confirmed keeps its original spelling.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;

use gpui::{Context, Window};
use serde_json::{Value, json};

use super::Hero;
use crate::transport::{self, UnaryFailure};

/// One `@path` or `@"quoted path"` token.
pub(super) struct Mention {
    /// Byte range of the token in the message text.
    pub(super) range: Range<usize>,
    pub(super) path: String,
    /// The path's last segment.
    pub(super) label: String,
    /// The path ends with `/`.
    pub(super) folder: bool,
}

/// Mentions of `text` in order: tokens that start the text or follow
/// whitespace, without trailing sentence punctuation unless quoted.
pub(super) fn mentions(text: &str) -> Vec<Mention> {
    let mut found = Vec::new();
    let mut previous: Option<char> = None;
    let mut chars = text.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        let starts = c == '@' && previous.is_none_or(char::is_whitespace);
        previous = Some(c);
        if !starts {
            continue;
        }
        let rest = &text[start + 1..];
        let quoted = rest
            .strip_prefix('"')
            .and_then(|body| body.find(['"', '\n']).filter(|end| *end > 0 && body[*end..].starts_with('"')));
        let raw_len = match quoted {
            Some(end) => end + 3,
            None => {
                let token = rest.find(char::is_whitespace).map_or(rest, |end| &rest[..end]);
                let trimmed = token.trim_end_matches(['.', ',', ';', ':', '!', '?', '，', '。', '；', '：', '！', '？']);
                trimmed.len() + 1
            }
        };
        if raw_len <= 1 {
            continue;
        }
        let raw = &text[start..start + raw_len];
        let path = raw[1..].trim_start_matches('"').trim_end_matches('"').to_owned();
        let label = path
            .split(['/', '\\'])
            .filter(|part| !part.is_empty())
            .next_back()
            .unwrap_or(&raw[1..])
            .to_owned();
        found.push(Mention {
            range: start..start + raw_len,
            folder: path.ends_with('/'),
            path,
            label,
        });
        // Skip the token so an `@` inside it starts nothing.
        while chars.peek().is_some_and(|(ix, _)| *ix < start + raw_len) {
            previous = chars.next().map(|(_, c)| c);
        }
    }
    found
}

#[derive(Clone, Copy, PartialEq)]
enum Presence {
    Probing,
    Present,
    Absent,
}

thread_local! {
    static PRESENCE: RefCell<HashMap<(String, String), Presence>> = RefCell::default();
    static PENDING: RefCell<Vec<(String, String)>> = RefCell::default();
}

/// Whether the Host confirmed `path` in `session`'s workspace. An unknown path
/// is queued for [`Hero::probe_mentions`] and reads as absent until then.
pub(super) fn present(session: &str, path: &str) -> bool {
    let key = (session.to_owned(), path.to_owned());
    PRESENCE.with_borrow_mut(|known| match known.get(&key) {
        Some(presence) => *presence == Presence::Present,
        None => {
            known.insert(key.clone(), Presence::Probing);
            PENDING.with_borrow_mut(|pending| pending.push(key));
            false
        }
    })
}

impl Hero {
    /// Stat the paths [`present`] queued, then repaint with the answers.
    pub(super) fn probe_mentions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (session, path) in PENDING.with_borrow_mut(std::mem::take) {
            cx.spawn_in(window, async move |hero, cx| {
                let result = transport::unary_result::<Value>(
                    "workspaceFiles/stat",
                    json!({"workspaceFileScopeId": session, "path": path}),
                )
                .await;
                // Oracle `presenceOf`: a directory is not a regular file but is present.
                let presence = match &result {
                    Ok(_) => Presence::Present,
                    Err(UnaryFailure::Remote(error)) => {
                        match error.get("code").and_then(Value::as_str) {
                            Some("workspace-file/not-regular-file") => Presence::Present,
                            Some("workspace-file/not-found") => Presence::Absent,
                            code => {
                                log::warn!("workspaceFiles/stat {path}: {code:?}");
                                Presence::Absent
                            }
                        }
                    }
                    Err(UnaryFailure::Transport(message)) => {
                        log::warn!("workspaceFiles/stat {path}: {message}");
                        Presence::Absent
                    }
                };
                PRESENCE.with_borrow_mut(|known| known.insert((session, path), presence));
                let _ = hero.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::mentions;

    fn paths(text: &str) -> Vec<String> {
        mentions(text).into_iter().map(|m| m.path).collect()
    }

    #[test]
    fn finds_plain_quoted_and_folder_mentions() {
        assert_eq!(paths("look at @demo_dir/calc.py, please"), ["demo_dir/calc.py"]);
        assert_eq!(paths("@\"a b.md\" and @src/"), ["a b.md", "src/"]);
        assert_eq!(paths("mail me@example.com or @ alone"), Vec::<String>::new());
        let found = mentions("see @src/");
        assert!(found[0].folder);
        assert_eq!(found[0].label, "src");
    }
}
