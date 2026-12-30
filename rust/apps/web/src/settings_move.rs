//! Moves the settings that the packages of 0.4.0 refuse into the places they
//! read, in the person's own patch file of a profile. Only those keys change:
//! comments, order and every other entry stay. A move that cannot be made
//! exactly is not made.

mod yaml_text;

use std::{
    fs, io,
    io::Write as _,
    path::{Path, PathBuf},
};

use dsh_cordis::js_bridge::parse_entry_yaml;
use dsh_util_atomic_write::units::u077b::{WriteFileAtomicOptions, write_file_atomic};
use serde_json::{Map, Value, json};
use yaml_text::{Kind, Node, comment_at};

const PATCH_FILE: &str = "cordis.patch.yml";
const BACKUP: &str = "cordis.patch.yml.before-0.4";

const FIRST_PROMPT: (&str, &str) = (
    "session-title-llm",
    "@deepseek-ai/dsh-session-title-first-prompt-llm",
);
const ALL_PROMPTS: (&str, &str) = (
    "optional-session-title-all-prompts",
    "@deepseek-ai/dsh-session-title-all-prompts-llm",
);
const TIMELINE: (&str, &str) = ("timeline-experimental", "@deepseek-ai/dsh-timeline");
const TRANSLATOR: (&str, &str) = ("translator", "@deepseek-ai/dsh-experimental-translator");
const COT: (&str, &str) = (
    "cot-translation",
    "@deepseek-ai/dsh-experimental-client-ui-cot-translation",
);
const FORGE_PANEL: (&str, &str) = ("forge-panel", "@deepseek-ai/dsh-experimental-client-ui-forge");
const WORKTREE: (&str, &str) = ("worktree", "@deepseek-ai/dsh-experimental-worktree");
const SLOT_PACKAGE: &str = "@deepseek-ai/dsh-auxiliary-model/slot";
const TITLE_SLOT: (&str, &str) = ("auxiliary-model-session-title", SLOT_PACKAGE);
const REPORT_SLOT: (&str, &str) = ("auxiliary-model-timeline-report", SLOT_PACKAGE);
const TRANSLATION_SLOT: (&str, &str) = ("auxiliary-model-translation", SLOT_PACKAGE);
const PAID: [&str; 2] = ["deepseek-account", "deepseek-official"];

/// Move the old settings of the profile in `profile_dir`, when the packages
/// below `install_directory` are the ones that need it. A failure is logged and
/// leaves the file as it is.
pub async fn move_old_settings(profile_dir: &Path, install_directory: &Path) {
    let package =
        install_directory.join("node_modules/@deepseek-ai/dsh-auxiliary-model/package.json");
    if !package.is_file() {
        return;
    }
    let path = profile_dir.join(PATCH_FILE);
    let all_prompts =
        crate::plugin_inventory::bundle_enabled(profile_dir, crate::title_plane::TITLES_BUNDLE);
    if let Err(error) = move_file(&path, all_prompts).await {
        tracing::warn!("old settings in {} were not moved: {error}", path.display());
    }
}

async fn move_file(path: &Path, all_prompts: bool) -> io::Result<()> {
    let before = match fs::read_to_string(path) {
        Ok(before) => before,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let Some(after) = moved(&before, all_prompts) else {
        return Ok(());
    };
    // A linked file is replaced where it is, so that the link stays.
    let target = fs::canonicalize(path)?;
    let permissions = fs::metadata(&target)?.permissions();
    #[cfg(unix)]
    let mode = std::os::unix::fs::PermissionsExt::mode(&permissions) & 0o777;
    #[cfg(not(unix))]
    let mode = 0o600;
    back_up(path, &before)?;
    write_file_atomic(
        &target,
        &after,
        WriteFileAtomicOptions {
            mode,
            dir_mode: None,
        },
    )
    .await
}

/// Keep the file as it was, under a name that no earlier copy has.
fn back_up(path: &Path, content: &str) -> io::Result<PathBuf> {
    for number in 1.. {
        let name = if number == 1 {
            BACKUP.to_owned()
        } else {
            format!("{BACKUP}-{number}")
        };
        let copy = path.with_file_name(name);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        match options.open(&copy) {
            Ok(mut file) => {
                file.write_all(content.as_bytes())?;
                file.sync_all()?;
                return Ok(copy);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    unreachable!("there is always a free name")
}

/// The file with every move made that can be made; `None` when nothing changes.
fn moved(before: &str, all_prompts: bool) -> Option<String> {
    let body = before.strip_prefix('\u{feff}').unwrap_or(before);
    let mut text = body.to_owned();
    for plan in [titles, timeline, translation, worktree_prefix] {
        match apply(&text, plan, all_prompts) {
            Ok(Some(next)) => text = next,
            Ok(None) => {}
            Err(reason) => {
                tracing::warn!("a setting of an earlier version stays where it is: {reason}")
            }
        }
    }
    (text != body).then(|| format!("{}{text}", &before[..before.len() - body.len()]))
}

/// What a new key holds, as the text it is written with.
#[derive(Clone)]
enum New {
    Raw(String),
    Model { provider: String, model: String },
}

impl New {
    fn value(&self) -> Result<Value, &'static str> {
        let parse = |raw: &str| {
            let read =
                parse_entry_yaml(&format!("v: {raw}\n")).map_err(|_| "a value cannot be copied")?;
            read.and_then(|mut read| read.get_mut("v").map(Value::take))
                .ok_or("a value cannot be copied")
        };
        Ok(match self {
            Self::Raw(raw) => parse(raw)?,
            Self::Model { provider, model } => {
                json!({ "provider": parse(provider)?, "model": parse(model)? })
            }
        })
    }

    fn flow(&self) -> String {
        match self {
            Self::Raw(raw) => raw.clone(),
            Self::Model { provider, model } => {
                format!("{{ provider: {provider}, model: {model} }}")
            }
        }
    }

    fn block(&self, key: &str, col: usize) -> Vec<String> {
        let pad = " ".repeat(col);
        match self {
            Self::Raw(raw) => vec![format!("{pad}{key}: {raw}")],
            Self::Model { provider, model } => vec![
                format!("{pad}{key}:"),
                format!("{pad}  provider: {provider}"),
                format!("{pad}  model: {model}"),
            ],
        }
    }
}

/// One change to the `config` of one row, or a row added at the end.
enum Op {
    Set {
        row: usize,
        key: &'static str,
        raw: &'static str,
    },
    Rename {
        row: usize,
        key: &'static str,
        to: &'static str,
    },
    Add {
        row: usize,
        key: &'static str,
        new: New,
    },
    Remove {
        row: usize,
        key: &'static str,
    },
    Append {
        id: &'static str,
        keys: Vec<(&'static str, New)>,
    },
}

/// The rows of a file as values and as places in its text, in the same order.
struct Rows<'a> {
    values: Vec<(String, &'a Value)>,
    nodes: Vec<&'a Node>,
    lines: &'a [&'a str],
}

impl<'a> Rows<'a> {
    /// The rows that are entry `which`, not those that only insert others.
    fn of(&self, which: (&str, &str)) -> Vec<usize> {
        (0..self.values.len())
            .filter(|&row| {
                let value = self.values[row].1;
                value.get("insert").is_none()
                    && match value["name"].as_str() {
                        Some(name) => {
                            name == which.1 && (which.1 != SLOT_PACKAGE || value["id"] == which.0)
                        }
                        None => value["id"] == which.0,
                    }
            })
            .collect()
    }

    /// The row whose `config` counts: a later one replaces an earlier one whole.
    fn effective(&self, rows: &[usize]) -> Option<usize> {
        let configured = rows
            .iter()
            .rev()
            .find(|&&row| self.values[row].1.get("config").is_some());
        configured.or(rows.last()).copied()
    }

    fn config(&self, row: usize) -> Option<&'a Map<String, Value>> {
        self.values[row].1.get("config")?.as_object()
    }

    fn has(&self, row: Option<usize>, key: &str) -> bool {
        row.and_then(|row| self.config(row))
            .is_some_and(|config| config.contains_key(key))
    }

    /// A value as it is written, for copying it elsewhere. It has to read as
    /// the value the file holds.
    fn raw(&self, row: usize, key: &str) -> Result<String, &'static str> {
        let pair = self
            .nodes
            .get(row)
            .and_then(|node| node.get("config")?.value.get(key));
        let value = &pair.ok_or("a value cannot be found in the text")?.value;
        let Kind::Scalar = value.kind else {
            return Err("a value that takes several lines is not copied");
        };
        let raw = self.lines[value.line][value.col..value.end].to_owned();
        let held = self.config(row).and_then(|config| config.get(key));
        if held != Some(&New::Raw(raw.clone()).value()?) {
            return Err("a value cannot be copied");
        }
        Ok(raw)
    }

    /// Put `keys` into the entry `slot`, or add that entry.
    fn give(&self, slot: (&'static str, &str), keys: Vec<(&'static str, New)>, ops: &mut Vec<Op>) {
        match self.effective(&self.of(slot)) {
            Some(row) => {
                for (key, new) in keys {
                    if !self.has(Some(row), key) {
                        ops.push(Op::Add { row, key, new });
                    }
                }
            }
            None => ops.push(Op::Append { id: slot.0, keys }),
        }
    }
}

type Plan = fn(&Rows<'_>, bool) -> Result<Vec<Op>, &'static str>;

/// The title's `provider` and `model` become the model of its task.
fn titles(rows: &Rows<'_>, all_prompts: bool) -> Result<Vec<Op>, &'static str> {
    let (used, other) = if all_prompts {
        (ALL_PROMPTS, FIRST_PROMPT)
    } else {
        (FIRST_PROMPT, ALL_PROMPTS)
    };
    let (used, other) = (rows.of(used), rows.of(other));
    let chosen = rows.effective(&used).or_else(|| rows.effective(&other));
    let named = |row: &usize| {
        rows.config(*row).is_some_and(|config| {
            ["provider", "model"]
                .iter()
                .all(|key| config.get(*key).is_some_and(|value| !value.is_null()))
        })
    };
    let set = rows.has(rows.effective(&rows.of(TITLE_SLOT)), "model");
    let mut ops = Vec::new();
    if let Some(row) = chosen.filter(named)
        && !set
    {
        let model = New::Model {
            provider: rows.raw(row, "provider")?,
            model: rows.raw(row, "model")?,
        };
        rows.give(TITLE_SLOT, vec![("model", model)], &mut ops);
    }
    for row in used.into_iter().chain(other) {
        // Half a pair names no model, so there is nothing to move it to.
        if set || named(&row) {
            for key in ["provider", "model"] {
                if rows.has(Some(row), key) {
                    ops.push(Op::Remove { row, key });
                }
            }
        }
    }
    Ok(ops)
}

fn timeline(rows: &Rows<'_>, _: bool) -> Result<Vec<Op>, &'static str> {
    carry(rows, TIMELINE, "reportReasoningEffort", REPORT_SLOT, "reasoningEffort")
}

/// The prefix of new branches belongs to the worktree service.
fn worktree_prefix(rows: &Rows<'_>, _: bool) -> Result<Vec<Op>, &'static str> {
    carry(rows, FORGE_PANEL, "worktreePrefix", WORKTREE, "namePrefix")
}

/// Move the value of one key to another entry, which keeps a value it has.
fn carry(
    rows: &Rows<'_>,
    from: (&str, &str),
    old: &'static str,
    to: (&'static str, &str),
    new: &'static str,
) -> Result<Vec<Op>, &'static str> {
    let found = rows.of(from);
    let mut ops = Vec::new();
    if let Some(row) = rows.effective(&found)
        && rows
            .config(row)
            .and_then(|config| config.get(old))
            .is_some_and(|value| !value.is_null())
        && !rows.has(rows.effective(&rows.of(to)), new)
    {
        rows.give(to, vec![(new, New::Raw(rows.raw(row, old)?))], &mut ops);
    }
    ops.extend(
        found
            .into_iter()
            .filter(|&row| rows.has(Some(row), old))
            .map(|row| Op::Remove { row, key: old }),
    );
    Ok(ops)
}

fn translation(rows: &Rows<'_>, _: bool) -> Result<Vec<Op>, &'static str> {
    let (translator, cot) = (rows.of(TRANSLATOR), rows.of(COT));
    let paid = |row: usize| -> Option<&'static str> {
        let provider = rows.config(row)?.get("provider")?.as_str()?;
        PAID.into_iter().find(|paid| *paid == provider)
    };
    // The reader's choice is the provider that requests name.
    let provider = rows
        .effective(&cot)
        .and_then(paid)
        .or_else(|| rows.effective(&translator).and_then(paid));
    let mut ops = Vec::new();
    for &row in cot.iter().chain(&translator) {
        if paid(row).is_some() {
            ops.push(Op::Set {
                row,
                key: "provider",
                raw: "llm",
            });
        }
    }
    for &row in &translator {
        for (old, new) in [
            ("deepseekTimeoutMs", "llmTimeoutMs"),
            ("deepseekMaxOutputTokens", "llmMaxOutputTokens"),
        ] {
            if rows.has(Some(row), old) {
                ops.push(if rows.has(Some(row), new) {
                    Op::Remove { row, key: old }
                } else {
                    Op::Rename {
                        row,
                        key: old,
                        to: new,
                    }
                });
            }
        }
    }
    if let Some(provider) = provider
        && !rows.has(rows.effective(&rows.of(TRANSLATION_SLOT)), "model")
    {
        let model = New::Model {
            provider: provider.to_owned(),
            model: "deepseek-flash".to_owned(),
        };
        let keys = vec![
            ("model", model),
            ("reasoningEffort", New::Raw("'off'".to_owned())),
        ];
        rows.give(TRANSLATION_SLOT, keys, &mut ops);
    }
    Ok(ops)
}

/// The lines of a file, each with its line break.
struct Text {
    lines: Vec<(String, String)>,
    eol: &'static str,
}

impl Text {
    fn new(content: &str) -> Self {
        let lines = content
            .split_inclusive('\n')
            .map(|line| {
                let text = line.trim_end_matches(['\n', '\r']);
                (text.to_owned(), line[text.len()..].to_owned())
            })
            .collect();
        Self {
            lines,
            eol: if content.contains("\r\n") {
                "\r\n"
            } else {
                "\n"
            },
        }
    }

    fn texts(&self) -> Vec<&str> {
        self.lines.iter().map(|(text, _)| text.as_str()).collect()
    }

    fn content(&self) -> String {
        self.lines
            .iter()
            .flat_map(|(text, eol)| [text.as_str(), eol.as_str()])
            .collect()
    }

    fn splice(&mut self, line: usize, from: usize, to: usize, with: &str) {
        self.lines[line].0.replace_range(from..to, with);
    }

    fn insert(&mut self, at: usize, texts: Vec<String>) {
        if let Some((_, eol)) = at.checked_sub(1).and_then(|line| self.lines.get_mut(line))
            && eol.is_empty()
        {
            *eol = self.eol.to_owned();
        }
        let eol = self.eol.to_owned();
        self.lines
            .splice(at..at, texts.into_iter().map(|text| (text, eol.clone())));
    }
}

/// The places of the rows, in the order of [`value_rows`].
fn node_rows<'a>(list: &'a Node, found: &mut Vec<&'a Node>) {
    let Kind::Seq(items) = &list.kind else { return };
    for item in items {
        if !matches!(item.kind, Kind::Map(_)) {
            continue;
        }
        found.push(item);
        if let Some(insert) = item.get("insert") {
            node_rows(&insert.value, found);
        }
        if item.get("group").is_some()
            && let Some(config) = item.get("config")
        {
            node_rows(&config.value, found);
        }
    }
}

/// The rows of a parsed file with their JSON pointers.
fn value_rows<'a>(list: &'a Value, at: &str, found: &mut Vec<(String, &'a Value)>) {
    for (index, item) in list.as_array().into_iter().flatten().enumerate() {
        if !item.is_object() {
            continue;
        }
        let at = format!("{at}/{index}");
        found.push((at.clone(), item));
        value_rows(&item["insert"], &format!("{at}/insert"), found);
        if item["group"] == true {
            value_rows(&item["config"], &format!("{at}/config"), found);
        }
    }
}

/// Make the changes of one plan, and keep them only if the file then reads as
/// exactly those changes and has every comment it had.
fn apply(content: &str, plan: Plan, all_prompts: bool) -> Result<Option<String>, &'static str> {
    // A file that cannot be read is left alone.
    let Ok(Some(mut expected)) = parse_entry_yaml(content) else {
        return Ok(None);
    };
    let mut text = Text::new(content);
    let (ops, pointers) = {
        let lines = text.texts();
        let root = yaml_text::read(&lines);
        let mut values = Vec::new();
        value_rows(&expected, "", &mut values);
        let mut nodes = Vec::new();
        if let Some(root) = &root {
            node_rows(root, &mut nodes);
        }
        let rows = Rows {
            values,
            nodes,
            lines: &lines,
        };
        let ops = plan(&rows, all_prompts);
        if rows.values.len() != rows.nodes.len() {
            // Only worth a word when there is something to move.
            return match ops {
                Ok(ops) if ops.is_empty() => Ok(None),
                _ => Err("the file is written in a way that cannot be edited in place"),
            };
        }
        (
            ops?,
            rows.values
                .into_iter()
                .map(|(at, _)| at)
                .collect::<Vec<_>>(),
        )
    };
    if ops.is_empty() {
        return Ok(None);
    }
    for op in &ops {
        edit_value(&mut expected, &pointers, op)?;
        edit_text(&mut text, op)
            .ok_or("the file is written in a way that cannot be edited in place")?;
    }
    let next = text.content();
    let read = parse_entry_yaml(&next).ok().flatten();
    if read.as_ref() != Some(&expected) || !keeps_comments(content, &next) {
        return Err("the changed file would not read as intended");
    }
    Ok(Some(next))
}

fn keeps_comments(before: &str, after: &str) -> bool {
    let comments = |text: &str| {
        let mut found: Vec<String> = text
            .lines()
            .filter_map(|line| comment_at(line).map(|at| line[at..].trim_end().to_owned()))
            .collect();
        found.sort();
        found
    };
    let mut left = comments(after).into_iter().peekable();
    comments(before).iter().all(|wanted| {
        while left.peek().is_some_and(|found| found < wanted) {
            left.next();
        }
        left.next_if_eq(wanted).is_some()
    })
}

fn edit_value(file: &mut Value, pointers: &[String], op: &Op) -> Result<(), &'static str> {
    if let Op::Append { id, keys } = op {
        let mut config = Map::new();
        for (key, new) in keys {
            config.insert((*key).to_owned(), new.value()?);
        }
        let rows = file.as_array_mut().ok_or("the file is not a list")?;
        rows.push(json!({ "id": id, "config": config }));
        return Ok(());
    }
    let (Op::Set { row, .. }
    | Op::Rename { row, .. }
    | Op::Add { row, .. }
    | Op::Remove { row, .. }) = op
    else {
        unreachable!("an added row is handled above")
    };
    let row = file
        .pointer_mut(&pointers[*row])
        .and_then(Value::as_object_mut)
        .ok_or("an entry is gone")?;
    let config = row.entry("config").or_insert_with(|| json!({}));
    if config.is_null() {
        *config = json!({});
    }
    let config = config.as_object_mut().ok_or("a config is not a mapping")?;
    match op {
        Op::Set { key, raw, .. } => {
            config.insert((*key).to_owned(), json!(raw));
        }
        Op::Rename { key, to, .. } => {
            let value = config.remove(*key).ok_or("a key is missing")?;
            config.insert((*to).to_owned(), value);
        }
        Op::Add { key, new, .. } => {
            config.insert((*key).to_owned(), new.value()?);
        }
        Op::Remove { key, .. } => {
            config.remove(*key);
        }
        Op::Append { .. } => {}
    }
    Ok(())
}

fn edit_text(text: &mut Text, op: &Op) -> Option<()> {
    let lines = text.texts();
    let root = yaml_text::read(&lines)?;
    let mut rows = Vec::new();
    node_rows(&root, &mut rows);
    let row = match op {
        Op::Append { id, keys } => {
            let pad = " ".repeat(root.col);
            let mut added = vec![format!("{pad}- id: {id}"), format!("{pad}  config:")];
            added.extend(
                keys.iter()
                    .flat_map(|(key, new)| new.block(key, root.col + 4)),
            );
            let end = text.lines.len();
            text.insert(end, added);
            return Some(());
        }
        Op::Set { row, .. }
        | Op::Rename { row, .. }
        | Op::Add { row, .. }
        | Op::Remove { row, .. } => *rows.get(*row)?,
    };
    let config = row.get("config");
    match op {
        Op::Set { key, raw, .. } => {
            let value = &config?.value.get(key)?.value;
            matches!(value.kind, Kind::Scalar).then_some(())?;
            let (line, from, to) = (value.line, value.col, value.end);
            text.splice(line, from, to, raw);
        }
        Op::Rename { key, to, .. } => {
            let pair = config?.value.get(key)?;
            let (line, from, end) = (pair.line, pair.col, pair.key_end);
            text.splice(line, from, end, to);
        }
        Op::Add { key, new, .. } => match config {
            None => {
                let Kind::Map(pairs) = &row.kind else {
                    return None;
                };
                (!row.flow).then_some(())?;
                let col = pairs.first()?.col;
                let mut added = vec![format!("{}config:", " ".repeat(col))];
                added.extend(new.block(key, col + 2));
                let at = row.last + 1;
                text.insert(at, added);
            }
            Some(config) => match &config.value.kind {
                Kind::Map(pairs) if config.value.flow => {
                    let line = config.value.line;
                    let close = config.value.end - 1;
                    let entry = format!("{key}: {}", new.flow());
                    match pairs.last() {
                        Some(pair) => {
                            let at = pair.value.end;
                            text.splice(line, at, at, &format!(", {entry}"));
                        }
                        None => {
                            let open = text.lines[line].0[..close].rfind('{')?;
                            text.splice(line, open + 1, close, &format!(" {entry} "));
                        }
                    }
                }
                Kind::Map(pairs) => {
                    let added = new.block(key, pairs.first()?.col);
                    let at = config.value.last + 1;
                    text.insert(at, added);
                }
                Kind::Empty => {
                    let added = new.block(key, config.col + 2);
                    let at = config.line + 1;
                    text.insert(at, added);
                }
                _ => return None,
            },
        },
        Op::Remove { key, .. } => {
            let config = config?;
            let Kind::Map(pairs) = &config.value.kind else {
                return None;
            };
            let index = pairs.iter().rposition(|pair| pair.key == *key)?;
            let pair = &pairs[index];
            if config.value.flow {
                let (line, from, to) = match (pairs.get(index + 1), index.checked_sub(1)) {
                    (Some(next), _) => (pair.line, pair.col, next.col),
                    (None, Some(previous)) => {
                        (pair.line, pairs[previous].value.end, pair.value.end)
                    }
                    (None, None) => (pair.line, pair.col, pair.value.end),
                };
                text.splice(line, from, to, "");
                return Some(());
            }
            text.lines[pair.line].0[..pair.col]
                .trim()
                .is_empty()
                .then_some(())?;
            let (first, last, alone) = (pair.line, pair.value.last, pairs.len() == 1);
            let (config_line, after_colon) = (config.line, config.key_end);
            let after_colon =
                after_colon + text.lines[config_line].0.get(after_colon..)?.find(':')? + 1;
            // The comments of the removed lines stay where they were.
            let mut kept = Vec::new();
            for (line, eol) in &text.lines[first..=last] {
                if let Some(at) = comment_at(line) {
                    let pad = line.len() - line.trim_start().len();
                    kept.push((format!("{}{}", " ".repeat(pad), &line[at..]), eol.clone()));
                }
            }
            text.lines.splice(first..=last, kept);
            if alone {
                text.splice(config_line, after_colon, after_colon, " {}");
            }
        }
        Op::Append { .. } => {}
    }
    Some(())
}

#[cfg(test)]
mod tests;
