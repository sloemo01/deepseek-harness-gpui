//! Live skill registry for the browser backend.
//!
//! Rust port of the oracle skill capability seam as the web profile composes
//! it: `packages/skill/skill-filesystem` discovery over project, custom, user,
//! and bundled roots; the web profile's bundled provider skills (`office`,
//! `official-plugins`, `personalized-pages`); the agent-preset package skills
//! directory (`dsh-doc`) as a custom root; the model-facing catalog and
//! `<skill_content>` rendering of `packages/skill/tool-skill`; and the
//! user-explicit `/name` invocation gesture.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dsh_core::events::{Message, MessageRole};
use dsh_core_agent::Agent;
use dsh_prelude::serde_json::{Value, json};
use dsh_prelude::yaml_rust2::{Yaml, YamlLoader};
use sha2::Digest;

pub const PROJECT_DSH_RANK: i64 = 100;
pub const PROJECT_AGENTS_RANK: i64 = 200;
pub const CUSTOM_RANK: i64 = 300;
pub const USER_DSH_RANK: i64 = 400;
pub const USER_AGENTS_RANK: i64 = 500;
pub const BUNDLED_SKILL_RANK: i64 = 600;
pub const CATALOG_DESCRIPTION_MAX_LENGTH: usize = 500;

pub const SKILL_TOOL_NAME: &str = "skill";
pub const SKILL_TOOL_DESCRIPTION: &str = "Load the full instructions for a skill. Call it before acting on a task that names or clearly matches a skill in the session skill catalog.";

/// One merged, loadable skill. Discovery loads bodies eagerly: roots are small
/// local directories, and an exact merged catalog must know the body the
/// winning candidate loads.
#[derive(Debug, Clone)]
pub struct SkillEntry {
    pub path: Option<String>,
    pub name: String,
    pub description: String,
    pub when_to_use: Option<String>,
    pub model_invocable: bool,
    pub user_invocable: bool,
    pub source: String,
    pub provider: String,
    pub rank: i64,
    pub resource_base: Option<SkillResourceBase>,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillResourceBase {
    Directory { path: String },
    Url { url: String },
    Opaque { description: String },
}

/// Kebab-case public skill-name grammar `^[a-z0-9]+(?:-[a-z0-9]+)*$`.
pub fn is_skill_name(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    name.split('-').all(|segment| {
        !segment.is_empty()
            && segment
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit())
    })
}

pub fn escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

/// Oracle `renderSkillContent`: one canonical `<skill_content>` shape shared by
/// the `skill` tool result and the user-explicit invocation injection.
pub fn render_skill_content(entry: &SkillEntry) -> String {
    let resource_hint: Vec<String> = match &entry.resource_base {
        None => vec![
            format!(
                "Resources for this skill are managed by provider \"{}\".",
                escape_text(&entry.provider)
            ),
            "Load referenced resources only as needed.".to_owned(),
        ],
        Some(SkillResourceBase::Directory { path }) => vec![
            format!("Base directory for this skill: {}", escape_text(path)),
            "Resolve relative paths mentioned by this skill against the base directory before using them. Load referenced resources only as needed.".to_owned(),
        ],
        Some(SkillResourceBase::Url { url }) => vec![
            format!("Base URL for this skill: {}", escape_text(url)),
            "Resolve relative URLs mentioned by this skill against the base URL before using them. Load referenced resources only as needed.".to_owned(),
        ],
        Some(SkillResourceBase::Opaque { description }) => vec![
            format!("Resources for this skill: {}", escape_text(description)),
            "Load referenced resources only as needed.".to_owned(),
        ],
    };
    [
        format!("<skill_content name=\"{}\">", escape_attr(&entry.name)),
        "<skill_resources>".to_owned(),
        resource_hint.join("\n"),
        "</skill_resources>".to_owned(),
        String::new(),
        "<skill_instructions>".to_owned(),
        entry.content.clone(),
        "</skill_instructions>".to_owned(),
        "</skill_content>".to_owned(),
    ]
    .join("\n")
}

struct ParsedSkillFile {
    name: String,
    description: String,
    when_to_use: Option<String>,
    model_invocable: bool,
    user_invocable: bool,
    content: String,
}

fn yaml_string(value: &Yaml) -> Option<String> {
    match value {
        Yaml::String(text) => Some(text.clone()),
        _ => None,
    }
}

fn frontmatter_boolean(hash: &Yaml, key: &str) -> Result<Option<bool>, String> {
    let value = &hash[key];
    if value.is_badvalue() {
        return Ok(None);
    }
    match value {
        Yaml::Boolean(flag) => Ok(Some(*flag)),
        Yaml::Integer(number) if *number == 1 => Ok(Some(true)),
        Yaml::Integer(number) if *number == 0 => Ok(Some(false)),
        Yaml::String(text) if text == "1" => Ok(Some(true)),
        Yaml::String(text) if text == "0" => Ok(Some(false)),
        Yaml::String(text) => match text.to_lowercase().as_str() {
            "true" | "yes" | "on" => Ok(Some(true)),
            "false" | "no" | "off" => Ok(Some(false)),
            _ => Err(format!("frontmatter field \"{key}\" must be a boolean")),
        },
        _ => Err(format!("frontmatter field \"{key}\" must be a boolean")),
    }
}

/// Parse the exact frontmatter/body contract of one skill Markdown file.
/// Invalid or incomplete files are ignored with a warning, matching the oracle
/// provider's per-entry containment.
fn parse_skill_file(path: &Path) -> Option<(ParsedSkillFile, String)> {
    let real = std::fs::canonicalize(path).ok()?;
    let raw = std::fs::read_to_string(&real).ok()?;
    let mut lines = raw.split_inclusive('\n');
    let first = lines.next()?.trim_end_matches('\n').trim_end_matches('\r');
    if first != "---" {
        tracing::warn!(
            "skill file {} ignored: missing YAML frontmatter",
            path.display()
        );
        return None;
    }
    let mut yaml_text = String::new();
    let mut body_start = None;
    let mut consumed = first.len() + 1;
    for line in lines.by_ref() {
        let trimmed = line.trim_end_matches('\n').trim_end_matches('\r');
        if trimmed == "---" {
            body_start = Some(consumed + line.len());
            break;
        }
        yaml_text.push_str(line);
        consumed += line.len();
    }
    let body_start = body_start?;
    let body = raw[body_start.min(raw.len())..].to_owned();
    let documents = match YamlLoader::load_from_str(&yaml_text) {
        Ok(documents) => documents,
        Err(error) => {
            tracing::warn!(
                "skill file {} ignored: invalid YAML frontmatter: {error}",
                path.display()
            );
            return None;
        }
    };
    let data = documents.into_iter().next().unwrap_or(Yaml::Null);
    if !matches!(data, Yaml::Hash(_)) {
        tracing::warn!(
            "skill file {} ignored: missing YAML frontmatter",
            path.display()
        );
        return None;
    }
    let name = yaml_string(&data["name"]).filter(|value| !value.is_empty());
    let description = yaml_string(&data["description"]).filter(|value| !value.is_empty());
    let (Some(name), Some(description)) = (name, description) else {
        tracing::warn!(
            "skill file {} ignored: frontmatter requires name and description",
            path.display()
        );
        return None;
    };
    if !is_skill_name(&name) {
        tracing::warn!(
            "skill file {} ignored: invalid skill name \"{name}\"",
            path.display()
        );
        return None;
    }
    if !data["disableModelInvocation"].is_badvalue()
        || !data["modelInvocable"].is_badvalue()
        || !data["userInvocable"].is_badvalue()
    {
        tracing::warn!(
            "skill file {} ignored: invalid invocation frontmatter: legacy invocation keys are unsupported",
            path.display()
        );
        return None;
    }
    let disable_model = match frontmatter_boolean(&data, "disable-model-invocation") {
        Ok(value) => value.unwrap_or(false),
        Err(error) => {
            tracing::warn!(
                "skill file {} ignored: invalid invocation frontmatter: {error}",
                path.display()
            );
            return None;
        }
    };
    let user_invocable = match frontmatter_boolean(&data, "user-invocable") {
        Ok(value) => value.unwrap_or(true),
        Err(error) => {
            tracing::warn!(
                "skill file {} ignored: invalid invocation frontmatter: {error}",
                path.display()
            );
            return None;
        }
    };
    let when_to_use = yaml_string(&data["whenToUse"]).filter(|value| !value.is_empty());
    Some((
        ParsedSkillFile {
            name,
            description,
            when_to_use,
            model_invocable: !disable_model,
            user_invocable,
            content: body.trim().to_owned(),
        },
        real.to_string_lossy().into_owned(),
    ))
}

fn resolve_dsh_home() -> PathBuf {
    if let Ok(configured) = std::env::var("DSH_HOME")
        && !configured.is_empty()
    {
        return PathBuf::from(configured);
    }
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into())).join(".dsh")
}

fn resolve_agents_home() -> PathBuf {
    if let Ok(configured) = std::env::var("DSH_AGENTS_HOME")
        && !configured.is_empty()
    {
        return PathBuf::from(configured);
    }
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into())).join(".agents")
}

/// Oracle `findProjectRoot`: nearest ancestor carrying `.git`, else the cwd itself.
pub fn find_project_root(cwd: &Path) -> PathBuf {
    let mut current = cwd.to_path_buf();
    loop {
        if current.join(".git").exists() {
            return current;
        }
        let Some(parent) = current.parent() else {
            return cwd.to_path_buf();
        };
        if parent == current {
            return cwd.to_path_buf();
        }
        current = parent.to_path_buf();
    }
}

struct SkillRoot {
    path: PathBuf,
    source: &'static str,
    rank: i64,
    skip_system: bool,
}

/// List one root's entries into candidates, sorted by entry name as the oracle
/// provider does before rank/order merging.
fn discover_root(root: &SkillRoot, provider: &str, out: &mut Vec<SkillEntry>) {
    let read_dir = match std::fs::read_dir(&root.path) {
        Ok(read_dir) => read_dir,
        Err(_) => return,
    };
    let mut entries: Vec<(String, PathBuf, bool)> = Vec::new();
    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if root.skip_system && name == ".system" {
            continue;
        }
        let path = entry.path();
        let is_directory = entry
            .file_type()
            .map(|kind| {
                if kind.is_symlink() {
                    std::fs::metadata(&path)
                        .map(|meta| meta.is_dir())
                        .unwrap_or(false)
                } else {
                    kind.is_dir()
                }
            })
            .unwrap_or(false);
        entries.push((name, path, is_directory));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    for (_name, path, is_directory) in entries {
        let (skill_path, directory) = if is_directory {
            (path.join("SKILL.md"), path.clone())
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("md") {
            (path.clone(), root.path.clone())
        } else {
            continue;
        };
        let Some((parsed, real_path)) = parse_skill_file(&skill_path) else {
            continue;
        };
        out.push(SkillEntry {
            path: Some(real_path),
            name: parsed.name,
            description: parsed.description,
            when_to_use: parsed.when_to_use,
            model_invocable: parsed.model_invocable,
            user_invocable: parsed.user_invocable,
            source: root.source.to_owned(),
            provider: provider.to_owned(),
            rank: root.rank,
            resource_base: Some(SkillResourceBase::Directory {
                path: directory.to_string_lossy().into_owned(),
            }),
            content: parsed.content,
        });
    }
}

/// Bundled provider skills of the oracle web profile plus the materialized
/// agent-preset custom skill directory, all shared process-wide.
pub struct BuiltinSkills {
    /// Materialized directory scanned as a custom root (rank 300): holds `dsh-doc/`.
    pub custom_dir: PathBuf,
    /// Provider-backed bundled entries (`office`, `official-plugins`, `personalized-pages`).
    pub entries: Vec<SkillEntry>,
}

const OFFICE_PYTHON_ENVIRONMENT_USER: &str = "Follow an explicit user or applicable AGENTS.md requirement for a Python environment. Otherwise use the project's or user's existing Python, such as `python3` or `python` on PATH. Before the first script, check that this Python can import the libraries the workflow needs. If Python or a library is missing, tell the user which packages to install; do not install packages into a global environment without the user's agreement.";

/// Materialize the embedded oracle skill assets under the state root and build
/// the bundled provider entries. `plugin_catalog_json` is the oracle-shaped
/// `bundleCatalogEntry` JSON array appended by the recommendation skills.
pub fn materialize_builtin_skills(
    state_root: &Path,
    plugin_catalog_json: &str,
) -> Result<BuiltinSkills, String> {
    let root = state_root.join("builtin-skills");
    for (relative, content) in crate::skill_assets::SKILL_ASSETS {
        // The agent-preset package layout is mirrored: its `skills` directory
        // holds exactly the `dsh-doc` bundle and is scanned as the custom root,
        // so the flat recommendation files and the office bundle must not sit
        // beside it.
        let mapped = if let Some(rest) = relative.strip_prefix("dsh-doc/") {
            format!("agent-preset-skills/dsh-doc/{rest}")
        } else {
            (*relative).to_owned()
        };
        let target = root.join(mapped);
        let unchanged = std::fs::read_to_string(&target)
            .map(|existing| existing == *content)
            .unwrap_or(false);
        if unchanged {
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("skill asset directory failed: {error}"))?;
        }
        std::fs::write(&target, content)
            .map_err(|error| format!("skill asset write failed: {error}"))?;
    }

    let custom_dir = root.join("agent-preset-skills");

    let office_dir = root.join("office");
    let office_skill = parse_skill_file(&office_dir.join("SKILL.md"));
    let mut entries = Vec::new();
    if let Some((office, _real)) = office_skill {
        entries.push(SkillEntry {
            path: None,
            name: "office".into(),
            description: office.description,
            when_to_use: office.when_to_use,
            model_invocable: true,
            user_invocable: true,
            source: "bundled".into(),
            provider: "dsh-office".into(),
            rank: BUNDLED_SKILL_RANK,
            resource_base: Some(SkillResourceBase::Directory {
                path: office_dir.to_string_lossy().into_owned(),
            }),
            content: format!(
                "{}\n\n## Python environment\n\n{}",
                office.content, OFFICE_PYTHON_ENVIRONMENT_USER
            ),
        });
    }

    let official_plugins = crate::skill_assets::SKILL_ASSETS
        .iter()
        .find(|(path, _)| *path == "official-plugins.md")
        .map(|(_, content)| *content)
        .unwrap_or_default()
        .trim()
        .to_owned();
    entries.push(SkillEntry {
        path: None,
        name: "official-plugins".into(),
        description: "Check DSH’s optional plugins when the user asks how to do or use something in this app, whether it can, or says a capability is missing or should change: tools, input, thinking or title display, session search, terminals, worktrees, agent teams, desktop control, automation, access, approvals, badges or signatures, plugins or plugin sources. Not a request to develop DSH, even in its own repository: load before reading files or source. Not for ordinary tasks, quoted wishes or declined offers.".into(),
        when_to_use: None,
        model_invocable: true,
        user_invocable: false,
        source: "bundled".into(),
        provider: "dsh-official-plugins".into(),
        rank: BUNDLED_SKILL_RANK,
        resource_base: None,
        content: format!("{official_plugins}\n## Official plugins\n\n{plugin_catalog_json}"),
    });

    let personalized_pages = crate::skill_assets::SKILL_ASSETS
        .iter()
        .find(|(path, _)| *path == "personalized-pages.md")
        .map(|(_, content)| *content)
        .unwrap_or_default()
        .trim()
        .to_owned();
    entries.push(SkillEntry {
        path: None,
        name: "personalized-pages".into(),
        description: "Plan an optional page or small tool when the user asks for a page, tab, panel, tool or interface in this app (even for one-off use), wants something to keep, revisit or update later, will keep changing data in your answer, or wants a live view of this app’s own data (Sessions, tasks, logs, workspace). Load this before reading any files or source; it says how to submit the proposal. Not for requested files or code, ordinary answers, existing-feature questions, quoted wishes or declined offers.".into(),
        when_to_use: None,
        model_invocable: true,
        user_invocable: false,
        source: "bundled".into(),
        provider: "dsh-personalized-pages".into(),
        rank: BUNDLED_SKILL_RANK,
        resource_base: None,
        content: format!("{personalized_pages}\n## Existing capabilities to check against this page plan\n\n{plugin_catalog_json}"),
    });

    Ok(BuiltinSkills {
        custom_dir,
        entries,
    })
}

/// Discover and merge the live catalog for one workspace cwd, applying the
/// oracle rank ordering: lower rank wins a duplicate name, then provider
/// order, then local order. Filesystem skills share the one `filesystem`
/// provider whose registration order is stable; bundled provider entries merge
/// at their ranks.
pub fn discover_skills(cwd: &Path, builtin: &BuiltinSkills) -> Vec<SkillEntry> {
    let mut candidates: Vec<(SkillEntry, i64)> = Vec::new();
    let project_root = find_project_root(cwd);
    let roots = [
        SkillRoot {
            path: project_root.join(".dsh/skills"),
            source: "project-dsh",
            rank: PROJECT_DSH_RANK,
            skip_system: false,
        },
        SkillRoot {
            path: project_root.join(".agents/skills"),
            source: "project-agents",
            rank: PROJECT_AGENTS_RANK,
            skip_system: false,
        },
        SkillRoot {
            path: builtin.custom_dir.clone(),
            source: "custom",
            rank: CUSTOM_RANK,
            skip_system: false,
        },
        SkillRoot {
            path: resolve_dsh_home().join("skills"),
            source: "user-dsh",
            rank: USER_DSH_RANK,
            skip_system: true,
        },
        SkillRoot {
            path: resolve_agents_home().join("skills"),
            source: "user-agents",
            rank: USER_AGENTS_RANK,
            skip_system: false,
        },
    ];
    let mut local_order = 0_i64;
    for root in &roots {
        let mut found = Vec::new();
        discover_root(root, "filesystem", &mut found);
        for entry in found {
            candidates.push((entry, local_order));
            local_order += 1;
        }
    }
    if let Ok(configured) = std::env::var("DSH_BUNDLED_SKILL_DIR")
        && !configured.is_empty()
    {
        let mut found = Vec::new();
        discover_root(
            &SkillRoot {
                path: PathBuf::from(configured),
                source: "bundled",
                rank: BUNDLED_SKILL_RANK,
                skip_system: false,
            },
            "filesystem",
            &mut found,
        );
        for entry in found {
            candidates.push((entry, local_order));
            local_order += 1;
        }
    }
    for entry in &builtin.entries {
        candidates.push((entry.clone(), local_order));
        local_order += 1;
    }
    candidates.sort_by(|a, b| a.0.rank.cmp(&b.0.rank).then(a.1.cmp(&b.1)));
    let mut seen = HashSet::new();
    let mut merged: Vec<SkillEntry> = Vec::new();
    for (entry, _order) in candidates {
        if !seen.insert(entry.name.clone()) {
            tracing::warn!(
                "skill \"{}\" from {} ignored because a higher-priority skill already exists",
                entry.name,
                entry.source
            );
            continue;
        }
        merged.push(entry);
    }
    merged.sort_by(|a, b| a.name.cmp(&b.name));
    merged
}

/// Shared live registry state: builtin entries plus the catalog scan entry
/// point. Reloaded per lookup so filesystem edits are live without watching.
pub struct SkillStore {
    pub builtin: BuiltinSkills,
}

impl SkillStore {
    /// Merged live catalog for one workspace cwd.
    pub fn list(&self, cwd: &Path) -> Vec<SkillEntry> {
        discover_skills(cwd, &self.builtin)
    }

    /// Winning skill definition for one name in one workspace's view.
    pub fn get(&self, cwd: &Path, name: &str) -> Option<SkillEntry> {
        if !is_skill_name(name) {
            return None;
        }
        self.list(cwd).into_iter().find(|entry| entry.name == name)
    }
}

/// Catalog entries use the oracle normalization: whitespace collapsed,
/// truncated at the configured maximum with a trailing ellipsis.
pub fn catalog_description(value: &str, max_length: usize) -> String {
    let normalized = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.chars().count() <= max_length {
        normalized
    } else {
        let truncated: String = normalized.chars().take(max_length - 3).collect();
        format!("{truncated}...")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogEntry {
    pub name: String,
    pub description: String,
}

pub fn catalog_entries(skills: &[SkillEntry]) -> Vec<CatalogEntry> {
    skills
        .iter()
        .map(|skill| CatalogEntry {
            name: skill.name.clone(),
            description: catalog_description(&skill.description, CATALOG_DESCRIPTION_MAX_LENGTH),
        })
        .collect()
}

/// sha256 hex over the canonical `JSON.stringify([name, description])` lines.
pub fn digest_catalog_entries(entries: &[CatalogEntry]) -> String {
    let canonical = entries
        .iter()
        .map(|entry| {
            dsh_prelude::serde_json::to_string(&json!([entry.name, entry.description]))
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut hasher = sha2::Sha256::new();
    hasher.update(canonical.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn render_catalog_lines(entries: &[CatalogEntry]) -> Vec<String> {
    entries
        .iter()
        .map(|entry| format!("- `{}`: {}", entry.name, escape_text(&entry.description)))
        .collect()
}

fn user_text_message(text: String, source: Value) -> Message {
    Message {
        role: MessageRole::User,
        content: json!([{ "type": "text", "text": text }]),
        id: Some(uuid::Uuid::new_v4().to_string()),
        source: Some(source),
        name: None,
    }
}

/// First publication of the session catalog, verbatim oracle prose.
pub fn render_catalog_message(entries: &[CatalogEntry]) -> Message {
    let text = [
        "<system-reminder>".to_owned(),
        if entries.is_empty() {
            "No skills could be confirmed in this discovery attempt.".to_owned()
        } else {
            "A skill is a reusable set of task-specific instructions. The following skills are available in this session:".to_owned()
        },
        String::new(),
        "<available_skills>".to_owned(),
        render_catalog_lines(entries).join("\n"),
        "</available_skills>".to_owned(),
        String::new(),
        if entries.is_empty() {
            "Wait for an updated catalog before calling the `skill` tool. Do not infer skill instructions from an empty catalog.".to_owned()
        } else {
            "If the user names a skill, or the task clearly matches a skill's description, call the `skill` tool with the exact skill name before taking task actions. Load all applicable skills, then follow their full instructions. This catalog contains summaries only; do not infer or follow a skill's instructions until it has been loaded.".to_owned()
        },
        "A user may also invoke a skill directly; its <skill_content> block then appears in this conversation. Follow it, and do not call the `skill` tool again for that skill.".to_owned(),
        "</system-reminder>".to_owned(),
    ]
    .join("\n");
    user_text_message(
        text,
        json!({
            "kind": "skill-catalog",
            "form": "catalog",
            "entries": entries.iter().map(|entry| json!({"name": entry.name, "description": entry.description})).collect::<Vec<_>>(),
        }),
    )
}

/// Replacement catalog after a published one changed, verbatim oracle prose.
pub fn render_catalog_update(entries: &[CatalogEntry]) -> Message {
    let availability = if entries.is_empty() {
        [
            "No skills are currently available through the `skill` tool. Do not use names from earlier skill catalogs.".to_owned(),
            "A user may still invoke a skill directly; its <skill_content> block then appears in this conversation. Follow it, and do not call the `skill` tool for it.".to_owned(),
        ]
    } else {
        [
            "Use only names in this replacement catalog. If the user names a listed skill, or the task clearly matches its description, call the `skill` tool with the exact name before acting.".to_owned(),
            "A user may also invoke a skill directly; its <skill_content> block then appears in this conversation. Follow it, and do not call the `skill` tool again for that skill.".to_owned(),
        ]
    };
    let text = [
        "<system-reminder>".to_owned(),
        "The available skill catalog changed. This complete catalog replaces every earlier available-skills list in this session:".to_owned(),
        String::new(),
        "<available_skills>".to_owned(),
        render_catalog_lines(entries).join("\n"),
        "</available_skills>".to_owned(),
        String::new(),
        availability.join("\n"),
        "</system-reminder>".to_owned(),
    ]
    .join("\n");
    user_text_message(
        text,
        json!({
            "kind": "skill-catalog",
            "form": "catalog",
            "update": true,
            "entries": entries.iter().map(|entry| json!({"name": entry.name, "description": entry.description})).collect::<Vec<_>>(),
        }),
    )
}

fn read_catalog_entries(source: &Value) -> Option<Vec<CatalogEntry>> {
    let entries = source.get("entries")?.as_array()?;
    let mut readable = Vec::new();
    for entry in entries {
        let name = entry.get("name").and_then(Value::as_str)?;
        let description = entry.get("description").and_then(Value::as_str)?;
        if name.is_empty() {
            return None;
        }
        readable.push(CatalogEntry {
            name: name.to_owned(),
            description: description.to_owned(),
        });
    }
    Some(readable)
}

pub struct CatalogHistory {
    pub visible_digest: Option<String>,
    pub published: bool,
}

/// Oracle `catalogHistory`: walk durable session events newest-first; the
/// newest visible catalog fixes the comparison digest, and any readable
/// catalog marks the session published.
pub fn catalog_history(agent: &Agent) -> CatalogHistory {
    let visible: HashSet<u64> = agent
        .session()
        .surface_nodes()
        .map(|nodes| nodes.into_iter().map(|seq| seq.get()).collect())
        .unwrap_or_default();
    let mut published = false;
    for event in agent.events().iter().rev() {
        if event.kind != "user/message" {
            continue;
        }
        let source = event.data.get("source");
        if source
            .and_then(|value| value.get("kind"))
            .and_then(Value::as_str)
            != Some("skill-catalog")
        {
            continue;
        }
        let Some(entries) = source.and_then(read_catalog_entries) else {
            continue;
        };
        let digest = digest_catalog_entries(&entries);
        published = true;
        if visible.contains(&event.seq.get()) {
            return CatalogHistory {
                visible_digest: Some(digest),
                published,
            };
        }
    }
    CatalogHistory {
        visible_digest: None,
        published,
    }
}

/// Oracle `invokedSkillNames`: whitespace-bounded `/name` tokens in first-seen
/// order from claimed user text, never from other sources.
pub fn invoked_skill_names(messages: &[Message]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for message in messages {
        let is_user = message
            .source
            .as_ref()
            .and_then(|source| source.get("kind"))
            .and_then(Value::as_str)
            == Some("user");
        if !is_user {
            continue;
        }
        let Some(blocks) = message.content.as_array() else {
            continue;
        };
        for block in blocks {
            if block.get("type").and_then(Value::as_str) != Some("text") {
                continue;
            }
            let Some(text) = block.get("text").and_then(Value::as_str) else {
                continue;
            };
            for name in scan_gesture_names(text) {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    names
}

fn scan_gesture_names(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut names = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '/' && (index == 0 || chars[index - 1].is_whitespace()) {
            let start = index + 1;
            let mut end = start;
            while end < chars.len()
                && (chars[end].is_ascii_lowercase()
                    || chars[end].is_ascii_digit()
                    || chars[end] == '-')
            {
                end += 1;
            }
            let candidate: String = chars[start..end].iter().collect();
            let boundary = end == chars.len() || chars[end].is_whitespace();
            if boundary && !candidate.is_empty() && is_skill_name(&candidate) {
                names.push(candidate);
            }
            index = end.max(index + 1);
        } else {
            index += 1;
        }
    }
    names
}

/// Render the `skill` tool's structured output value through the same
/// canonical `<skill_content>` shape, oracle `output.render`.
pub fn render_skill_content_output(value: &Value) -> String {
    let entry = SkillEntry {
        path: None,
        name: value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        description: String::new(),
        when_to_use: None,
        model_invocable: true,
        user_invocable: true,
        source: String::new(),
        provider: value
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        rank: 0,
        resource_base: value.get("resourceBase").and_then(|base| {
            match base.get("kind").and_then(Value::as_str) {
                Some("directory") => Some(SkillResourceBase::Directory {
                    path: base
                        .get("path")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                }),
                Some("url") => Some(SkillResourceBase::Url {
                    url: base
                        .get("url")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                }),
                Some("opaque") => Some(SkillResourceBase::Opaque {
                    description: base
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                }),
                _ => None,
            }
        }),
        content: value
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
    };
    render_skill_content(&entry)
}

/// Injected skill-invocation message, oracle `skill-invocation` source shape.
pub fn skill_invocation_message(entry: &SkillEntry) -> Message {
    user_text_message(
        render_skill_content(entry),
        json!({
            "kind": "skill-invocation",
            "name": entry.name,
            "form": "instructions",
        }),
    )
}

/// One session's catalog answer of the `skills/list` Remote: user-invocable
/// entries in catalog order.
pub fn skill_list_value(skills: &[SkillEntry]) -> Value {
    let rows: Vec<Value> = skills
        .iter()
        .filter(|skill| skill.user_invocable)
        .map(|skill| {
            let mut row = dsh_prelude::serde_json::Map::new();
            if let Some(path) = &skill.path {
                row.insert("path".into(), json!(path));
            }
            row.insert("name".into(), json!(skill.name));
            row.insert("description".into(), json!(skill.description));
            if let Some(when_to_use) = &skill.when_to_use {
                row.insert("whenToUse".into(), json!(when_to_use));
            }
            row.insert("modelInvocable".into(), json!(skill.model_invocable));
            Value::Object(row)
        })
        .collect();
    json!({ "skills": rows })
}

pub type SharedSkillStore = Arc<SkillStore>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_name_grammar() {
        assert!(is_skill_name("dsh-doc"));
        assert!(is_skill_name("office"));
        assert!(!is_skill_name("Office"));
        assert!(!is_skill_name("-lead"));
        assert!(!is_skill_name("trail-"));
        assert!(!is_skill_name(""));
    }

    #[test]
    fn gesture_scanning_matches_oracle_boundaries() {
        assert_eq!(scan_gesture_names("/dsh-doc tell me"), vec!["dsh-doc"]);
        assert_eq!(scan_gesture_names("use /office now"), vec!["office"]);
        assert!(scan_gesture_names("/usr/bin is a path").is_empty());
        assert!(scan_gesture_names("5/8 fraction").is_empty());
        assert!(scan_gesture_names("email a/b").is_empty());
        assert_eq!(scan_gesture_names("/office"), vec!["office"]);
    }

    #[test]
    fn frontmatter_parsing_reads_invocation_flags() {
        let root = std::env::temp_dir().join(format!("dsh-skill-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("SKILL.md");
        std::fs::write(
            &file,
            "---\nname: test-skill\ndescription: A test.\ndisable-model-invocation: true\n---\n\nBody text.\n",
        )
        .unwrap();
        let (parsed, _) = parse_skill_file(&file).expect("parse");
        assert_eq!(parsed.name, "test-skill");
        assert!(!parsed.model_invocable);
        assert!(parsed.user_invocable);
        assert_eq!(parsed.content, "Body text.");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn digest_matches_canonical_json_lines() {
        let entries = vec![CatalogEntry {
            name: "a".into(),
            description: "b".into(),
        }];
        let mut hasher = sha2::Sha256::new();
        hasher.update("[\"a\",\"b\"]".as_bytes());
        assert_eq!(
            digest_catalog_entries(&entries),
            format!("{:x}", hasher.finalize())
        );
    }
}
