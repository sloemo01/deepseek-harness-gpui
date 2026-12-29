//! Pure enablement-patch decisions used by the comment-preserving file editor.

use serde_json::Value;

/// Flatten entries depth-first, following only groups addressable by patch composition.
pub fn flatten_entries(rows: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    fn visit(row: &Value, out: &mut Vec<Value>) {
        out.push(row.clone());
        if row.get("group").and_then(Value::as_bool).unwrap_or(false) {
            if let Some(children) = row.get("config").and_then(Value::as_array) {
                for child in children {
                    visit(child, out);
                }
            }
        }
    }
    for row in rows {
        visit(row, &mut out);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnabledPatchEdit {
    /// Existing matching override already carries the desired value.
    Unchanged,
    /// Replace the last matching override's `disabled` value.
    Update { index: usize, disabled: bool },
    /// Remove a switch-only override because remaining layers already imply the desired state.
    Remove { index: usize },
    /// Append `{id, disabled}` after existing insertions.
    Append { id: String, disabled: bool },
}

fn literal_disabled(row: &Value) -> Option<bool> {
    row.get("disabled").and_then(Value::as_bool)
}

fn implied_disabled(composed_without_patch: &[Value], id: &str) -> Option<bool> {
    flatten_entries(composed_without_patch)
        .iter()
        .rev()
        .find(|entry| entry.get("id").and_then(Value::as_str) == Some(id))
        .map(|entry| literal_disabled(entry).unwrap_or(false))
}

fn only_switch(patch: &Value) -> bool {
    patch.as_object().is_some_and(|object| {
        object.contains_key("id")
            && object.contains_key("disabled")
            && object.keys().all(|key| key == "id" || key == "disabled")
            && object["disabled"].is_boolean()
    })
}

/// Decide the semantic edit for one enablement request. The caller's YAML editor
/// applies this decision while preserving comments and anchors.
pub fn plugin_enabled_patch(
    patches: &[Value],
    composed_without_each: impl Fn(usize) -> Vec<Value>,
    composed_with_append: &[Value],
    id: &str,
    name: &str,
    enabled: bool,
) -> EnabledPatchEdit {
    let desired_disabled = !enabled;
    let mut target: Option<usize> = None;
    for (index, patch) in patches.iter().enumerate().rev() {
        let Some(object) = patch.as_object() else {
            continue;
        };
        if object.get("id").and_then(Value::as_str) != Some(id) || object.contains_key("insert") {
            continue;
        }
        if object
            .get("name")
            .and_then(Value::as_str)
            .is_none_or(|expected| expected == name)
        {
            target = Some(index);
            break;
        }
    }
    if let Some(index) = target {
        let patch = &patches[index];
        let implied = implied_disabled(&composed_without_each(index), id) == Some(desired_disabled);
        if only_switch(patch) && implied {
            return EnabledPatchEdit::Remove { index };
        }
        if literal_disabled(patch) == Some(desired_disabled) {
            return EnabledPatchEdit::Unchanged;
        }
        return EnabledPatchEdit::Update {
            index,
            disabled: desired_disabled,
        };
    }
    if implied_disabled(composed_with_append, id) == Some(desired_disabled) {
        EnabledPatchEdit::Unchanged
    } else {
        EnabledPatchEdit::Append {
            id: id.into(),
            disabled: desired_disabled,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn switching_an_entry_leaves_a_disabled_in_its_config_alone() {
        let switched = |text: &str, disabled: bool| {
            let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
            let span = item_spans(&text.lines().collect::<Vec<_>>())[0].clone();
            update_item(&mut lines, &span, disabled);
            lines.join("\n")
        };
        assert_eq!(
            switched("- id: x\n  config:\n    disabled: false\n    a: 1", true),
            "- id: x\n  disabled: true\n  config:\n    disabled: false\n    a: 1"
        );
        assert_eq!(
            switched("- config:\n    disabled: false\n  id: x\n\n- id: y", true),
            "- config:\n    disabled: false\n  disabled: true\n  id: x\n\n- id: y"
        );
        assert_eq!(
            switched("- id: x\n  config:\n    disabled: true\n  disabled: true # mine", false),
            "- id: x\n  config:\n    disabled: true\n  disabled: false # mine"
        );
        assert_eq!(switched("-   id: x\n    name: y", true), "-   id: x\n    disabled: true\n    name: y");
    }

    #[test]
    fn switching_an_entry_in_braces_changes_only_its_own_field() {
        let switched = |text: &str| {
            let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
            let span = item_spans(&text.lines().collect::<Vec<_>>())[0].clone();
            update_item(&mut lines, &span, true);
            lines.join("\n")
        };
        for (before, after) in [
            ("- {id: x, disabled: false}", "- {id: x, disabled: true}"),
            ("- {id: x}", "- {id: x, disabled: true}"),
            ("- { id: x, }", "- { id: x, disabled: true }"),
            ("- {id: x, config: {disabled: false}}", "- {id: x, config: {disabled: false}, disabled: true}"),
            ("- {id: x, config: {disabled: false}, disabled: false}", "- {id: x, config: {disabled: false}, disabled: true}"),
            ("- {disabled: false, id: x} # mine: {a}", "- {disabled: true, id: x} # mine: {a}"),
            ("- {id: x, \"disabled\":false}", "- {id: x, \"disabled\": true}"),
            ("- &a {id: x, note: \"}, disabled: false\"}", "- &a {id: x, note: \"}, disabled: false\", disabled: true}"),
            ("- {id: x, note: 'it''s, disabled: no'}", "- {id: x, note: 'it''s, disabled: no', disabled: true}"),
            ("- {id: x, note: it's, disabled: false}", "- {id: x, note: it's, disabled: true}"),
            ("- {id: x, # one, two\n   config: [1, 2]\n  }\n- id: y", "- {id: x, # one, two\n   config: [1, 2], disabled: true\n  }\n- id: y"),
            ("- {id: x, # why\n   disabled: false # so\n  }", "- {id: x, # why\n   disabled: true # so\n  }"),
            ("- disabled: false # mine\n  id: x", "- disabled: true # mine\n  id: x"),
            ("- id: x # not {disabled: false}", "- id: x # not {disabled: false}\n  disabled: true"),
        ] {
            assert_eq!(switched(before), after);
        }
    }

    #[test]
    fn flattens_group_children_depth_first() {
        let rows = vec![
            json!({"id":"a","group":true,"config":[{"id":"b","group":true,"config":[{"id":"c"}]}]}),
        ];
        let ids: Vec<_> = flatten_entries(&rows)
            .iter()
            .map(|v| v["id"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(ids, ["a", "b", "c"]);
    }

    #[test]
    fn chooses_update_remove_append_or_unchanged() {
        let patches = vec![json!({"id":"x","name":"pkg","disabled":true})];
        assert_eq!(
            plugin_enabled_patch(&patches, |_| vec![], &[], "x", "pkg", true),
            EnabledPatchEdit::Update {
                index: 0,
                disabled: false
            }
        );
        assert_eq!(
            plugin_enabled_patch(
                &[json!({"id":"x","disabled":true})],
                |_| vec![json!({"id":"x","disabled":true})],
                &[],
                "x",
                "pkg",
                false
            ),
            EnabledPatchEdit::Remove { index: 0 }
        );
        assert_eq!(
            plugin_enabled_patch(&[], |_| vec![], &[json!({"id":"x"})], "x", "pkg", false),
            EnabledPatchEdit::Append {
                id: "x".into(),
                disabled: true
            }
        );
    }
}

use dsh_boot_app_boot::units::u093a::{
    bundle_patch_paths, compose_entries, load_optional_patches, read_profile_manifest,
    resolve_bundle_dir,
};
use dsh_util_atomic_write::{WriteFileAtomicOptions, write_file_atomic};
use std::fs;
use std::path::PathBuf;

/// Runtime locations needed to edit one profile patch file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginPatchContext {
    pub install_anchor: PathBuf,
    pub dir: PathBuf,
    pub patch_path: PathBuf,
}

#[derive(Debug, Clone)]
struct ItemSpan {
    start: usize,
    end: usize,
}

fn is_item_start(line: &str) -> bool {
    line.starts_with("- ") || line == "-" || line.starts_with("-\t")
}

fn item_spans(lines: &[&str]) -> Vec<ItemSpan> {
    let starts: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| is_item_start(line).then_some(index))
        .collect();
    starts
        .iter()
        .enumerate()
        .map(|(position, start)| {
            let end = starts.get(position + 1).copied().unwrap_or(lines.len());
            ItemSpan { start: *start, end }
        })
        .collect()
}

fn yaml_string(value: &str) -> String {
    if value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '@'))
        && !value.is_empty()
    {
        value.to_owned()
    } else {
        serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into())
    }
}

fn scalar_line(disabled: bool) -> String {
    format!("  disabled: {}", if disabled { "true" } else { "false" })
}

/// An entry written as `{id: x, config: {…}}`, also over several lines.
struct InlineEntry {
    /// The value of its own `disabled`; one in its config does not count.
    disabled: Option<std::ops::Range<usize>>,
    /// Where a further field goes, and whether a comma comes before it.
    end: usize,
    comma: bool,
}

/// Reads the entry whose `{` is at `open`. `None` when it does not end.
fn inline_entry(text: &str, open: usize) -> Option<InlineEntry> {
    let (mut depth, mut quote, mut comment) = (0usize, None, false);
    let (mut name, mut colon) = (None, None);
    let mut disabled = None;
    let mut last = '{';
    let mut end = open + 1;
    let mut chars = text[open..].char_indices().map(|(at, c)| (at + open, c)).peekable();
    while let Some((at, c)) = chars.next() {
        if comment {
            comment = c != '\n';
            continue;
        }
        if let Some(open) = quote {
            if c == '\\' && open == '"' {
                chars.next();
            } else if c == open && !(c == '\'' && chars.next_if(|(_, next)| *next == '\'').is_some()) {
                quote = None;
            }
            (last, end) = (c, at + c.len_utf8());
            continue;
        }
        if c == '#' && text[..at].ends_with([' ', '\t', '\n']) {
            comment = true;
            continue;
        }
        let ends = depth == 1 && matches!(c, ',' | '}');
        if ends && let (Some(name), Some(colon)) = (name.take(), colon.take()) {
            if text[name..colon].trim().trim_matches(['"', '\'']) == "disabled" {
                let value = &text[colon + 1..end.max(colon + 1)];
                let start = colon + 1 + value.len() - value.trim_start().len();
                disabled = Some(start..end.max(start));
            }
        }
        match c {
            '{' | '[' => depth += 1,
            '}' if depth == 1 => {
                return Some(InlineEntry { disabled, end, comma: !matches!(last, '{' | ',') });
            }
            '}' | ']' => depth = depth.checked_sub(1)?,
            ':' if depth == 1 && colon.is_none() => colon = Some(at),
            // A quote inside a plain word is a letter of it.
            '"' | '\'' if matches!(last, '{' | '[' | ',' | ':') => quote = Some(c),
            _ => {}
        }
        if !c.is_whitespace() {
            (last, end) = (c, at + c.len_utf8());
            if depth == 1 && !matches!(c, '{' | '}' | ',') {
                name.get_or_insert(at);
            }
        }
    }
    None
}

/// Sets `disabled` in an entry written with braces. False for any other entry.
fn update_inline_item(lines: &mut Vec<String>, span: &ItemSpan, disabled: bool) -> bool {
    let mut text = lines[span.start..span.end].join("\n");
    // After the dash there can be an anchor or a tag.
    let mut open = 1;
    loop {
        open += text[open..].len() - text[open..].trim_start().len();
        if !text[open..].starts_with(['&', '!']) {
            break;
        }
        open += text[open..].find(char::is_whitespace).unwrap_or(text.len() - open);
    }
    if !text[open..].starts_with('{') {
        return false;
    }
    let Some(entry) = inline_entry(&text, open) else {
        return false;
    };
    match entry.disabled {
        Some(value) => {
            let space = if text[..value.start].ends_with(':') { " " } else { "" };
            text.replace_range(value, &format!("{space}{disabled}"));
        }
        None => {
            let comma = if entry.comma { "," } else { "" };
            text.insert_str(entry.end, &format!("{comma} disabled: {disabled}"));
        }
    }
    lines.splice(span.start..span.end, text.split('\n').map(str::to_owned));
    true
}

fn update_item(lines: &mut Vec<String>, span: &ItemSpan, disabled: bool) {
    if update_inline_item(lines, span, disabled) {
        return;
    }
    // Fields of the entry itself; a deeper `disabled` belongs to its config.
    let field = field_indent(&lines[span.start]);
    let indent = |line: &str| line.len() - line.trim_start().len();
    for index in span.start..span.end {
        let line = &lines[index];
        let own = index == span.start || indent(line) == field;
        if !own || !line.get(field..).is_some_and(|text| text.starts_with("disabled:")) {
            continue;
        }
        let comment = line.find('#').map(|position| line[position..].to_owned());
        let prefix = &line[..field];
        lines[index] = format!(
            "{prefix}disabled: {}{}",
            disabled,
            comment.map(|c| format!(" {c}")).unwrap_or_default()
        );
        return;
    }
    // After the first field, with whatever is nested below it.
    let mut insert_at = span.start + 1;
    for index in span.start + 1..span.end {
        let line = &lines[index];
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if indent(line) <= field {
            break;
        }
        insert_at = index + 1;
    }
    lines.insert(insert_at, format!("{}{}", " ".repeat(field), scalar_line(disabled).trim_start()));
}

/// Column the fields of a list entry start in: that of the text after `- `.
fn field_indent(start: &str) -> usize {
    let dash = start.find('-').unwrap_or_default() + 1;
    let rest = &start[dash..];
    let text = rest.trim_start();
    if text.is_empty() || text.starts_with('#') { dash + 1 } else { dash + rest.len() - text.len() }
}

fn structural_line(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return false;
    }
    line.starts_with('-') || line.starts_with(' ') || line.starts_with('\t')
}

fn remove_item(lines: &mut Vec<String>, span: &ItemSpan) {
    let mut kept: Vec<String> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if index >= span.start && index < span.end && structural_line(line) {
            continue;
        }
        kept.push(line.clone());
    }
    // Removing a list item can leave only comments. YAML requires the document
    // itself to remain a sequence, so retain the explicit empty sequence.
    if !kept
        .iter()
        .any(|line| is_item_start(line) || line.trim() == "[]")
    {
        if let Some(position) = kept
            .iter()
            .position(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        {
            kept.insert(position, "[]".into());
        } else {
            kept.push("[]".into());
        }
    }
    *lines = kept;
}

fn append_item(lines: &mut Vec<String>, id: &str, disabled: bool) {
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    if lines.len() == 1 && lines[0].trim() == "[]" {
        lines.clear();
    } else if lines.iter().any(|line| line.trim() == "[]")
        && !lines.iter().any(|line| is_item_start(line))
    {
        lines.retain(|line| line.trim() != "[]");
    }
    if !lines.is_empty() {
        lines.push(String::new());
    }
    lines.push(format!("- id: {}", yaml_string(id)));
    lines.push(scalar_line(disabled));
}

pub fn bundle_patch_rows(context: &PluginPatchContext) -> Result<Vec<Vec<Value>>, String> {
    let manifest = read_profile_manifest("dsh", &context.dir)?;
    let mut overlays = Vec::new();
    for name in manifest.bundles() {
        // One damaged plugin is left out, as at startup; the others can still
        // be listed and switched.
        match bundle_rows(context, &name) {
            Ok(rows) => overlays.extend(rows),
            Err(error) => eprintln!("dsh: plugin {name} is left out: {error}"),
        }
    }
    Ok(overlays)
}

fn bundle_rows(context: &PluginPatchContext, name: &str) -> Result<Vec<Vec<Value>>, String> {
    let package_dir = resolve_bundle_dir("dsh", name, &context.install_anchor, &context.dir)?;
    let package = read_profile_manifest("dsh", &package_dir)?;
    let Some(bundle) = package.bundle().cloned() else {
        return Ok(Vec::new());
    };
    let mut overlays = Vec::new();
    for file in bundle_patch_paths(&package_dir, &bundle)? {
        overlays.extend(load_optional_patches("dsh", &file)?);
    }
    Ok(overlays)
}

/// Update the last applicable enablement override in `cordis.yml` without
/// discarding comments, aliases, expressions, or unrelated entries.
///
/// Returns whether the file changed. Malformed/non-sequence YAML is rejected
/// before the atomic write, so the existing file is never partially replaced.
pub async fn write_plugin_enabled(
    context: &PluginPatchContext,
    id: &str,
    name: &str,
    enabled: bool,
) -> Result<bool, String> {
    let original = match fs::read_to_string(&context.patch_path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.to_string()),
    };
    let patches = load_optional_patches("dsh", &context.patch_path)?.unwrap_or_default();
    let bundle_rows = bundle_patch_rows(context)?;
    let composition = |exclude: Option<usize>| {
        // `readBundlePatches` in the launcher supplies already-composed bundle
        // layer rows as one ordered patch stream before the profile patch. Raw
        // overlay rows are flattened here for the same comparison: later rows
        // override earlier rows in one composition input.
        let mut rows: Vec<Value> = bundle_rows.clone().into_iter().flatten().collect();
        rows.extend(
            patches
                .iter()
                .enumerate()
                .filter(|(index, _)| Some(*index) != exclude)
                .map(|(_, row)| row.clone()),
        );
        compose_entries(&[rows])
    };
    let decision = plugin_enabled_patch(
        &patches,
        |index| composition(Some(index)),
        &composition(None),
        id,
        name,
        enabled,
    );
    if decision == EnabledPatchEdit::Unchanged {
        return Ok(false);
    }
    let mut lines: Vec<String> = original.lines().map(str::to_owned).collect();
    if original.ends_with('\n') {
        // `lines()` drops the terminal empty logical line; output adds it back.
    }
    let spans = item_spans(&lines.iter().map(String::as_str).collect::<Vec<_>>());
    match decision {
        EnabledPatchEdit::Unchanged => return Ok(false),
        EnabledPatchEdit::Update { index, disabled } => {
            let Some(span) = spans.get(index) else {
                return Err(format!("dsh: patch entry {index} cannot be edited safely"));
            };
            update_item(&mut lines, span, disabled);
        }
        EnabledPatchEdit::Remove { index } => {
            let Some(span) = spans.get(index) else {
                return Err(format!("dsh: patch entry {index} cannot be edited safely"));
            };
            // Anchors and aliases are syntax the semantic JSON projection cannot
            // see. Removing one could orphan a later alias, so such a switch is
            // updated in place even when composition would make it redundant.
            let anchored = lines[span.start..span.end]
                .iter()
                .any(|line| line.contains('&') || line.contains('*'));
            if anchored {
                update_item(&mut lines, span, !enabled);
            } else {
                remove_item(&mut lines, span);
            }
        }
        EnabledPatchEdit::Append { id, disabled } => append_item(&mut lines, &id, disabled),
    }
    let mut output = lines.join("\n");
    output.push('\n');
    if output == original {
        return Ok(false);
    }
    // Validate before replacing the user's document. This catches scanner
    // mistakes as well as syntax generated for unusual identifiers.
    let temp = context.patch_path.with_extension("cordis.yml.validate");
    fs::write(&temp, &output).map_err(|e| e.to_string())?;
    let valid = load_optional_patches("dsh", &temp).map(|_| ());
    let _ = fs::remove_file(&temp);
    valid?;
    write_file_atomic(
        &context.patch_path,
        output,
        WriteFileAtomicOptions {
            mode: 0o600,
            dir_mode: None,
        },
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(true)
}
