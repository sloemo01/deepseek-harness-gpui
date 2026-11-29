//! `@` completion candidate projection, drilled-listing breadcrumbs, and the
//! file context-menu reference payload — the platform-neutral half of
//! `packages/client/ui-reference/src/client/index.ts` and `context-menu.ts`.
//!
//! Rows carry only what distinguishes them: a file names its parent directory
//! (nothing at the workspace root), a directory listing names none because its
//! breadcrumb already does, and a session names its workspace only when that
//! workspace is not the current one.

use std::rc::Rc;

use dsh_client_ui_primitives::units::u129a::{RelativeTime, relative_time};
use dsh_prelude::serde::{Deserialize, Serialize};
use dsh_util_workspace_path::{
    abbreviate_home_path, file_address_for, resolve_workspace_path, workspace_title_of,
};

use super::{Kind, format_mention, mention_path};
use crate::units::u147c::dict::{Key, Translator};

/// One breadcrumb of a drilled directory listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    pub label: String,
    pub value: String,
    /// Set on the deepest crumb — the directory currently being listed.
    pub current: bool,
}

/// The candidate row icon the input trigger renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowIcon {
    File,
    Folder,
    Session,
}

impl RowIcon {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Folder => "folder",
            Self::Session => "session",
        }
    }
}

/// One row of the `@` completion menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CandidateRow {
    pub name: String,
    /// The parent directory for a file row, or the `location · age` line of a
    /// session row; absent when it would repeat what the row already shows.
    pub description: Option<String>,
    pub icon: RowIcon,
    pub section: String,
    /// `directory_value` / JSON payload `on_pick` parses back.
    pub value: String,
    /// Directory rows drill into a deeper listing rather than settling.
    pub drill: bool,
}

/// The `kind` a `FileReferenceCandidate` carries on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "lowercase")]
pub enum CandidateKind {
    File,
    Directory,
}

impl CandidateKind {
    fn grammar(self) -> Kind {
        match self {
            Self::File => Kind::File,
            Self::Directory => Kind::Folder,
        }
    }
}

/// The decoded value one candidate row or drill payload carries — the exact
/// JSON shape `onPick` reads back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "dsh_prelude::serde", tag = "kind", rename_all = "camelCase")]
pub enum ReferenceCandidateValue {
    #[serde(rename = "file")]
    File {
        #[serde(rename = "fileKind")]
        file_kind: CandidateKind,
        label: String,
        mention: String,
    },
    #[serde(rename = "session")]
    Session { label: String, mention: String },
}

/// One host file discovery candidate.
pub struct FileCandidateInput<'a> {
    pub path: &'a str,
    pub kind: CandidateKind,
}

/// One host session discovery candidate.
pub struct SessionCandidateInput<'a> {
    pub mention: &'a str,
    pub cwd: Option<&'a str>,
    pub same_workspace: bool,
}

/// Spell a listed mention by its absolute path, so the sent text names the
/// same file after the Session's directory moves. Returns the listed spelling
/// when the path is already absolute, no directory is known, or the absolute
/// path cannot be written as a mention.
pub fn absolute_mention(mention: &str, directory: Option<&str>) -> String {
    let Some(listed) = mention_path(mention) else {
        return mention.to_string();
    };
    let path = resolve_workspace_path(directory, listed);
    if path == listed {
        return mention.to_string();
    }
    format_mention(&path, Kind::File, mention.starts_with("@\""))
        .unwrap_or_else(|| mention.to_string())
}

/// The breadcrumb of a drilled directory listing, from the workspace root
/// down to the directory being listed. Only a drill produces one: a path the
/// user typed carries its own context in the draft. A trail whose steps
/// cannot all be written back as mention text shows no header instead.
pub fn crumbs_for(query: &str, quoted: bool, drilled: bool, t: &Translator) -> Option<Vec<Crumb>> {
    if !drilled {
        return None;
    }
    let slash = query.rfind('/')?;
    let segments: Vec<&str> = query[..slash]
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    let root = t.t(Key::CrumbRoot);
    let mut crumbs = vec![Crumb {
        label: root.clone(),
        value: directory_value(&root, if quoted { "@\"" } else { "@" }),
        current: false,
    }];
    for (index, segment) in segments.iter().enumerate() {
        let path = segments[..=index].join("/");
        let mention = format_mention(&path, Kind::Folder, quoted)?;
        crumbs.push(Crumb {
            label: (*segment).to_string(),
            value: directory_value(segment, &mention),
            current: index == segments.len() - 1,
        });
    }
    Some(crumbs)
}

/// Project one directory destination as the drill payload `on_pick` already
/// understands.
pub fn directory_value(label: &str, mention: &str) -> String {
    dsh_prelude::serde_json::to_string(&ReferenceCandidateValue::File {
        file_kind: CandidateKind::Directory,
        label: label.to_string(),
        mention: mention.to_string(),
    })
    .expect("candidate values are always serializable")
}

/// Project one host file candidate into its menu row; empty when the path
/// cannot be written as a mention.
pub fn file_candidate(
    candidate: &FileCandidateInput<'_>,
    preserve_quote: bool,
    with_location: bool,
    t: &Translator,
) -> Vec<CandidateRow> {
    let Some(mention) = format_mention(candidate.path, candidate.kind.grammar(), preserve_quote)
    else {
        return Vec::new();
    };
    let slash = candidate.path.rfind('/');
    let name = match slash {
        Some(index) => &candidate.path[index + 1..],
        None => candidate.path,
    };
    let parent = match slash {
        Some(index) => &candidate.path[..index],
        None => "",
    };
    let directory = candidate.kind == CandidateKind::Directory;
    let value = dsh_prelude::serde_json::to_string(&ReferenceCandidateValue::File {
        file_kind: candidate.kind,
        label: name.to_string(),
        mention,
    })
    .expect("candidate values are always serializable");
    vec![CandidateRow {
        name: format!("{name}{}", if directory { "/" } else { "" }),
        // The location is the parent alone: repeating the name the row already
        // shows says nothing, and a workspace-root entry has no parent to name.
        description: (with_location && !parent.is_empty()).then(|| parent.to_string()),
        icon: if directory {
            RowIcon::Folder
        } else {
            RowIcon::File
        },
        section: t.t(Key::SectionFiles),
        value,
        drill: directory,
    }]
}

/// Project one host session candidate into its menu row. Candidates are
/// ranked by workspace affinity, so the location only tells the user
/// something when it is not the workspace they are already in.
pub fn session_candidate(
    candidate: &SessionCandidateInput<'_>,
    label: &str,
    updated_at: i64,
    now: i64,
    home: Option<&str>,
    section: &str,
    t: &Translator,
) -> CandidateRow {
    let age = match relative_time(updated_at, now) {
        RelativeTime::Now => t.t(Key::TimeNow),
        RelativeTime::Minutes(n) => t.t_with(Key::TimeMinutes, &[("n", &n.to_string())]),
        RelativeTime::Hours(n) => t.t_with(Key::TimeHours, &[("n", &n.to_string())]),
        RelativeTime::Days(n) => t.t_with(Key::TimeDays, &[("n", &n.to_string())]),
        RelativeTime::Months(n) => t.t_with(Key::TimeMonths, &[("n", &n.to_string())]),
        RelativeTime::Years(n) => t.t_with(Key::TimeYears, &[("n", &n.to_string())]),
    };
    let location = if candidate.same_workspace {
        None
    } else {
        match candidate.cwd {
            None => Some(t.t(Key::CandidateNoCwd)),
            Some(cwd) => Some(abbreviate_home_path(cwd, home)),
        }
    };
    let value = dsh_prelude::serde_json::to_string(&ReferenceCandidateValue::Session {
        label: label.to_string(),
        mention: candidate.mention.to_string(),
    })
    .expect("candidate values are always serializable");
    CandidateRow {
        name: label.to_string(),
        description: Some(match location {
            None => age,
            Some(location) => format!("{location} · {age}"),
        }),
        icon: RowIcon::Session,
        section: section.to_string(),
        value,
        drill: false,
    }
}

/// Decode the value one row carries. Like the TypeScript `JSON.parse`, a
/// malformed machine-generated value is a loud failure, not an empty pick.
pub fn parse_candidate(
    value: Option<&str>,
) -> Option<Result<ReferenceCandidateValue, dsh_prelude::serde_json::Error>> {
    value.map(dsh_prelude::serde_json::from_str)
}

/// The trigger-menu gesture applied to one candidate row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickAction {
    Pick,
    Drill,
}

/// The source-owned outcome of `onPick`: either continue completion with the
/// literal drill text or insert one atomic reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickOutcome {
    Drill { text: String },
    Insert(InsertReference),
    Ignored,
}

/// Project a picked candidate exactly as the oracle `reference` source does.
/// A directory drill keeps the listed descent text and confirms nothing; a
/// settling file or folder pick resolves to the Session directory, confirms
/// the sent echo as present, and becomes an atomic insertion. Foreign rows
/// without a value are ignored, while malformed source-owned JSON remains a
/// loud error like the oracle's `JSON.parse`.
pub fn pick_candidate(
    value: Option<&str>,
    action: PickAction,
    directory: Option<&str>,
    mut confirm: impl FnMut(&str),
) -> Result<PickOutcome, dsh_prelude::serde_json::Error> {
    let Some(parsed) = parse_candidate(value) else {
        return Ok(PickOutcome::Ignored);
    };
    match parsed? {
        ReferenceCandidateValue::File {
            file_kind,
            label,
            mention,
        } => {
            if file_kind == CandidateKind::Directory && action == PickAction::Drill {
                return Ok(PickOutcome::Drill { text: mention });
            }
            let mention = absolute_mention(&mention, directory);
            // The Host has just listed this path, so its sent echo renders as
            // a chip without another stat.
            confirm(mention_path(&mention).unwrap_or(mention.as_str()));
            Ok(PickOutcome::Insert(InsertReference {
                source: "reference",
                reference: mention.clone(),
                label: if file_kind == CandidateKind::Directory {
                    format!("{label}/")
                } else {
                    label
                },
                appearance: if file_kind == CandidateKind::Directory {
                    "folder"
                } else {
                    "file"
                },
                clipboard_text: mention,
            }))
        }
        ReferenceCandidateValue::Session { label, mention } => {
            Ok(PickOutcome::Insert(InsertReference {
                source: "reference",
                reference: mention.clone(),
                label,
                appearance: "session",
                clipboard_text: mention,
            }))
        }
    }
}

/// Build the resource address opened for a transcript reference. Only file
/// appearances navigate; folders and sessions deliberately have no navigation
/// behavior in the oracle.
pub fn open_file_reference(
    session_id: &str,
    directory: Option<&str>,
    reference: &str,
    appearance: &str,
) -> Option<String> {
    if appearance != "file" {
        return None;
    }
    let path = mention_path(reference)?;
    Some(file_address_for(session_id, directory, path))
}

/// Build the JSON value carried by the shared `file` context-menu target for
/// one transcript chip. Resolution is a function so callers can evaluate it at
/// gesture time, matching the oracle's live workspace-root behavior.
pub fn file_context_value(
    session_id: &str,
    directory: Option<&str>,
    path: &str,
) -> dsh_prelude::serde_json::Value {
    dsh_prelude::serde_json::json!({
        "sessionId": session_id,
        "path": resolve_workspace_path(directory, path),
    })
}

/// Capture the oracle's lazy file-menu target factory. The workspace root is
/// read when the gesture runs, so a chip rendered before the Session directory
/// arrives still opens its menu against the live root.
pub fn lazy_file_context_value(
    session_id: impl Into<String>,
    directory: Rc<dyn Fn() -> Option<String>>,
    path: impl Into<String>,
) -> impl Fn() -> dsh_prelude::serde_json::Value {
    let session_id = session_id.into();
    let path = path.into();
    move || file_context_value(&session_id, directory().as_deref(), &path)
}

/// The `file` target fields the shared context menu gives this package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMenuTarget {
    pub session_id: String,
    pub path: String,
}

/// Decode the package-owned `file` target. Foreign or malformed targets do not
/// produce the reference action at all.
pub fn file_menu_target(value: &dsh_prelude::serde_json::Value) -> Option<FileMenuTarget> {
    Some(FileMenuTarget {
        session_id: value.get("sessionId")?.as_str()?.to_string(),
        path: value.get("path")?.as_str()?.to_string(),
    })
}

/// Presentation-independent result of the `reference.file/addToChat` resolver.
/// `insert` is present whenever the path can be written as a mention; `disabled`
/// additionally follows the draft editability checked when the menu opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMenuAction {
    pub insert: Option<InsertReference>,
    pub disabled: bool,
}

/// Resolve the file menu's sole action. The target path is normally already
/// resolved by its lazy chip factory; resolving it against the current Session
/// directory again preserves the oracle registration exactly and is a no-op
/// for absolute spellings.
pub fn resolve_file_menu_action(
    target: Option<&FileMenuTarget>,
    directory: Option<&str>,
    editable: bool,
) -> FileMenuAction {
    let insert = target.and_then(|target| add_to_chat_reference(directory, &target.path));
    FileMenuAction {
        disabled: insert.is_none() || !editable,
        insert,
    }
}

/// One reference inserted into a Session draft.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InsertReference {
    pub source: &'static str,
    pub reference: String,
    pub label: String,
    pub appearance: &'static str,
    pub clipboard_text: String,
}

/// Build the insertion the `reference.file` context menu captures for its
/// Session draft: the absolute mention spelling and the workspace title of
/// the file. Returns `None` — the menu entry's disabled state — when the
/// resolved path cannot be written as a mention.
pub fn add_to_chat_reference(
    directory: Option<&str>,
    target_path: &str,
) -> Option<InsertReference> {
    let path = resolve_workspace_path(directory, target_path);
    let mention = format_mention(&path, Kind::File, false)?;
    Some(InsertReference {
        source: "reference",
        reference: mention.clone(),
        label: workspace_title_of(&path),
        appearance: "file",
        clipboard_text: mention,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_ui_prelude::Locale;

    fn t() -> Translator {
        Translator::new(Locale::En)
    }

    #[test]
    fn absolute_mentions_keep_relative_and_unwritable_spellings() {
        assert_eq!(
            absolute_mention("@src/a.rs", Some("/repo")),
            "@/repo/src/a.rs"
        );
        assert_eq!(absolute_mention("@/x/a.rs", Some("/repo")), "@/x/a.rs");
        assert_eq!(absolute_mention("@src/a.rs", None), "@src/a.rs");
        assert_eq!(
            absolute_mention("@\"my docs/a.rs\"", Some("/r")),
            "@\"/r/my docs/a.rs\""
        );
    }

    #[test]
    fn crumbs_cover_only_drilled_listings_with_a_slash() {
        let t = t();
        assert!(crumbs_for("src/", false, false, &t).is_none());
        assert!(crumbs_for("noslash", false, true, &t).is_none());
        let crumbs = crumbs_for("src/deep/", false, true, &t).unwrap();
        assert_eq!(crumbs.len(), 3);
        assert_eq!(crumbs[0].label, "Workspace");
        assert!(!crumbs[0].current);
        assert_eq!(crumbs[1].label, "src");
        assert!(!crumbs[1].current);
        assert_eq!(crumbs[2].label, "deep");
        assert!(crumbs[2].current);
        let parsed = parse_candidate(Some(&crumbs[1].value)).unwrap().unwrap();
        assert_eq!(
            parsed,
            ReferenceCandidateValue::File {
                file_kind: CandidateKind::Directory,
                label: "src".into(),
                mention: "@src/".into(),
            }
        );
    }

    #[test]
    fn file_rows_name_the_parent_only_with_a_location_header() {
        let t = t();
        let input = FileCandidateInput {
            path: "src/main.rs",
            kind: CandidateKind::File,
        };
        let rows = file_candidate(&input, false, true, &t);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "main.rs");
        assert_eq!(rows[0].description.as_deref(), Some("src"));
        assert_eq!(rows[0].section, "Files & folders");
        assert!(!rows[0].drill);
        // No location without the header, or at the workspace root.
        assert!(
            file_candidate(&input, false, false, &t)[0]
                .description
                .is_none()
        );
        let root = FileCandidateInput {
            path: "README.md",
            kind: CandidateKind::File,
        };
        assert!(
            file_candidate(&root, false, true, &t)[0]
                .description
                .is_none()
        );
        let directory = FileCandidateInput {
            path: "src",
            kind: CandidateKind::Directory,
        };
        let row = &file_candidate(&directory, false, false, &t)[0];
        assert_eq!(row.name, "src/");
        assert!(row.drill);
        assert_eq!(row.icon, RowIcon::Folder);
    }

    #[test]
    fn session_rows_compose_location_and_age() {
        let t = t();
        let hour = 3_600_000;
        let candidate = SessionCandidateInput {
            mention: "@[Fix bug](dsh-session:abc)",
            cwd: Some("/home/u/project"),
            same_workspace: false,
        };
        let row = session_candidate(
            &candidate,
            "Fix bug",
            1_000_000,
            1_000_000 + 2 * hour,
            Some("/home/u"),
            "Sessions",
            &t,
        );
        assert_eq!(row.description.as_deref(), Some("~/project · 2h"));
        assert_eq!(row.icon, RowIcon::Session);
        let same = SessionCandidateInput {
            same_workspace: true,
            ..candidate
        };
        let row = session_candidate(&same, "Fix bug", 1_000_000, 1_000_000, None, "Sessions", &t);
        assert_eq!(row.description.as_deref(), Some("now"));
        let unknown = SessionCandidateInput {
            cwd: None,
            same_workspace: false,
            ..candidate
        };
        let row = session_candidate(&unknown, "x", 0, 0, None, "Sessions", &t);
        assert_eq!(row.description.as_deref(), Some("(no cwd) · now"));
    }

    #[test]
    fn candidate_values_round_trip_through_json() {
        let value = directory_value("src", "@src/");
        let parsed = parse_candidate(Some(&value)).unwrap().unwrap();
        assert_eq!(
            parsed,
            ReferenceCandidateValue::File {
                file_kind: CandidateKind::Directory,
                label: "src".into(),
                mention: "@src/".into(),
            }
        );
        assert!(parse_candidate(None).is_none());
        assert!(parse_candidate(Some("not json")).unwrap().is_err());
    }

    #[test]
    fn add_to_chat_reference_resolves_and_titles() {
        let insert = add_to_chat_reference(Some("/repo"), "src/a.rs").unwrap();
        assert_eq!(insert.reference, "@/repo/src/a.rs");
        assert_eq!(insert.label, "a.rs");
        assert_eq!(insert.appearance, "file");
        assert_eq!(insert.clipboard_text, "@/repo/src/a.rs");
        assert!(add_to_chat_reference(Some("/r"), "bad\ttab.rs").is_none());
    }

    #[test]
    fn picks_match_the_oracle_drill_insert_and_confirmation_split() {
        let directory = directory_value("src", "@src/");
        let mut confirmed = Vec::new();
        assert_eq!(
            pick_candidate(
                Some(&directory),
                PickAction::Drill,
                Some("/workspace"),
                |path| { confirmed.push(path.to_string()) }
            )
            .unwrap(),
            PickOutcome::Drill {
                text: "@src/".into()
            }
        );
        assert!(confirmed.is_empty());
        assert_eq!(
            pick_candidate(
                Some(&directory),
                PickAction::Pick,
                Some("/workspace"),
                |path| { confirmed.push(path.to_string()) }
            )
            .unwrap(),
            PickOutcome::Insert(InsertReference {
                source: "reference",
                reference: "@/workspace/src/".into(),
                label: "src/".into(),
                appearance: "folder",
                clipboard_text: "@/workspace/src/".into(),
            })
        );
        assert_eq!(confirmed, ["/workspace/src/"]);

        let file = dsh_prelude::serde_json::to_string(&ReferenceCandidateValue::File {
            file_kind: CandidateKind::File,
            label: "a b.md".into(),
            mention: "@\"docs/a b.md\"".into(),
        })
        .unwrap();
        assert_eq!(
            pick_candidate(Some(&file), PickAction::Pick, Some("/workspace"), |_| {}).unwrap(),
            PickOutcome::Insert(InsertReference {
                source: "reference",
                reference: "@\"/workspace/docs/a b.md\"".into(),
                label: "a b.md".into(),
                appearance: "file",
                clipboard_text: "@\"/workspace/docs/a b.md\"".into(),
            })
        );
    }

    #[test]
    fn session_picks_are_atomic_and_foreign_or_bad_values_keep_their_oracle_shape() {
        let value = dsh_prelude::serde_json::to_string(&ReferenceCandidateValue::Session {
            label: "Research".into(),
            mention: "@[Research](dsh-session:abc)".into(),
        })
        .unwrap();
        assert_eq!(
            pick_candidate(Some(&value), PickAction::Pick, None, |_| {}).unwrap(),
            PickOutcome::Insert(InsertReference {
                source: "reference",
                reference: "@[Research](dsh-session:abc)".into(),
                label: "Research".into(),
                appearance: "session",
                clipboard_text: "@[Research](dsh-session:abc)".into(),
            })
        );
        assert_eq!(
            pick_candidate(None, PickAction::Pick, None, |_| {}).unwrap(),
            PickOutcome::Ignored
        );
        assert!(pick_candidate(Some("not json"), PickAction::Pick, None, |_| {}).is_err());
    }

    #[test]
    fn open_and_context_navigation_use_session_scoped_file_addresses() {
        assert_eq!(
            open_file_reference("target", Some("/workspace"), "@\"docs/a b.md\"", "file")
                .as_deref(),
            Some("dsh-resource://file/session/target//workspace/docs/a%20b.md")
        );
        assert_eq!(
            open_file_reference("target", None, "@notes/readme.md", "file").as_deref(),
            Some("dsh-resource://file/session/target/notes/readme.md")
        );
        assert!(open_file_reference("target", None, "@docs/", "folder").is_none());
        assert!(
            open_file_reference("target", None, "@[Research](dsh-session:abc)", "session")
                .is_none()
        );
        assert_eq!(
            file_context_value("original", Some("/workspace"), "docs/a b.md"),
            dsh_prelude::serde_json::json!({
                "sessionId": "original",
                "path": "/workspace/docs/a b.md",
            })
        );
    }

    #[test]
    fn lazy_file_context_targets_read_the_live_workspace_root() {
        let root = std::rc::Rc::new(std::cell::RefCell::new(None));
        let target = lazy_file_context_value(
            "original",
            {
                let root = root.clone();
                std::rc::Rc::new(move || root.borrow().clone())
            },
            "docs/a.md",
        );
        assert_eq!(
            target(),
            dsh_prelude::serde_json::json!({"sessionId":"original","path":"docs/a.md"})
        );
        *root.borrow_mut() = Some("/workspace".to_string());
        assert_eq!(
            target(),
            dsh_prelude::serde_json::json!({"sessionId":"original","path":"/workspace/docs/a.md"})
        );
        assert_eq!(
            file_menu_target(&target()),
            Some(FileMenuTarget {
                session_id: "original".into(),
                path: "/workspace/docs/a.md".into(),
            })
        );
    }

    #[test]
    fn file_menu_action_is_disabled_for_unditable_or_unwritable_targets() {
        let target = FileMenuTarget {
            session_id: "original".into(),
            path: "docs/a b.md".into(),
        };
        assert_eq!(
            resolve_file_menu_action(Some(&target), Some("/workspace"), true),
            FileMenuAction {
                insert: Some(InsertReference {
                    source: "reference",
                    reference: "@\"/workspace/docs/a b.md\"".into(),
                    label: "a b.md".into(),
                    appearance: "file",
                    clipboard_text: "@\"/workspace/docs/a b.md\"".into(),
                }),
                disabled: false,
            }
        );
        assert!(resolve_file_menu_action(Some(&target), Some("/workspace"), false).disabled);
        assert!(resolve_file_menu_action(None, Some("/workspace"), true).disabled);
        assert_eq!(
            resolve_file_menu_action(
                Some(&FileMenuTarget {
                    session_id: "original".into(),
                    path: "bad\tname".into(),
                }),
                None,
                true,
            )
            .insert,
            None
        );
    }
}
