//! PTC mode TypeScript SDK codegen.
//!
//! Exact deterministic projection ported from
//! `packages/core/tool-executor-ptc/src/ts-types.ts` for the enforced JSON
//! Schema subset.

use dsh_core_tools::units::u022a::assert_supported_json_schema;
use dsh_prelude::serde_json::{Map, Value, json};
use dsh_sandbox_sandbox::units::u110b::{ESCALATION_TARGETS, sandbox_permissions_description};

#[derive(Debug, Clone, PartialEq)]
pub struct ToolSdkSchema {
    pub name: String,
    pub description: String,
    pub parameters: Value,
    pub output: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PtcProgramFormat {
    #[default]
    FunctionBody,
    Repl,
    Script,
}

fn valid_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_' || first == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

fn render_key(name: &str) -> String {
    if valid_identifier(name) {
        name.to_owned()
    } else {
        dsh_prelude::serde_json::to_string(name).unwrap_or_else(|_| "\"\"".into())
    }
}

fn pad(indent: usize) -> String {
    "  ".repeat(indent)
}

fn doc_lines(description: Option<&Value>, indent: usize) -> Vec<String> {
    let Some(description) = description
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        return Vec::new();
    };
    let collapsed = description.split_whitespace().collect::<Vec<_>>().join(" ");
    vec![format!(
        "{}/** {} */",
        pad(indent),
        collapsed.replace("*/", "*\\/")
    )]
}

fn render_scalar(value: &Value) -> String {
    dsh_prelude::serde_json::to_string(value).unwrap_or_else(|_| "unknown".into())
}

fn render_constrained_scalar(node: &Value, schema_type: &str) -> String {
    let broad = if schema_type == "integer" {
        "number"
    } else {
        schema_type
    };
    if let Some(value) = node.get("const") {
        return render_scalar(value);
    }
    if let Some(values) = node.get("enum").and_then(Value::as_array) {
        return values
            .iter()
            .map(render_scalar)
            .collect::<Vec<_>>()
            .join(" | ");
    }
    broad.to_owned()
}

fn contains_union_or_intersection(text: &str) -> bool {
    text.contains('|') || text.contains('&')
}

fn render_schema(schema: &Value, indent: usize) -> String {
    if let Some(branches) = schema.get("oneOf").and_then(Value::as_array) {
        return branches
            .iter()
            .map(|branch| render_schema(branch, indent))
            .collect::<Vec<_>>()
            .join(" | ");
    }
    let Some(schema_type) = schema.get("type").and_then(Value::as_str) else {
        return "JsonValue".into();
    };
    match schema_type {
        "string" | "number" | "integer" | "boolean" | "null" => {
            render_constrained_scalar(schema, schema_type)
        }
        "array" => {
            let Some(items) = schema.get("items") else {
                return "JsonValue[]".into();
            };
            let child = render_schema(items, indent);
            if contains_union_or_intersection(&child) {
                format!("({child})[]")
            } else {
                format!("{child}[]")
            }
        }
        "object" => {
            let open = schema.get("additionalProperties") != Some(&Value::Bool(false));
            let empty = dsh_prelude::serde_json::Map::new();
            let properties = schema
                .get("properties")
                .and_then(Value::as_object)
                .unwrap_or(&empty);
            if properties.is_empty() {
                return if open {
                    "Record<string, JsonValue>".into()
                } else {
                    "Record<string, never>".into()
                };
            }
            let required: std::collections::HashSet<&str> = schema
                .get("required")
                .and_then(Value::as_array)
                .map(|items| items.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let mut out = String::from("{");
            for (name, property) in properties {
                for line in doc_lines(property.get("description"), indent + 1) {
                    out.push('\n');
                    out.push_str(&line);
                }
                out.push('\n');
                out.push_str(&pad(indent + 1));
                out.push_str(&render_key(name));
                if !required.contains(name.as_str()) {
                    out.push('?');
                }
                out.push_str(": ");
                out.push_str(&render_schema(property, indent + 1));
                out.push(';');
            }
            out.push('\n');
            out.push_str(&pad(indent));
            out.push('}');
            out
        }
        _ => "unknown".into(),
    }
}

/// Map one enforced JSON-Schema node to a TypeScript type literal. Malformed
/// or unsupported inputs degrade to `unknown` without throwing.
pub fn json_schema_to_ts(schema: &Value, indent: usize) -> String {
    if assert_supported_json_schema(schema).is_err() {
        return "unknown".into();
    }
    render_schema(schema, indent)
}

fn render_sdk_instructions(program_format: PtcProgramFormat) -> String {
    let program_description = if program_format == PtcProgramFormat::FunctionBody {
        "the body of an async TypeScript function (erasable syntax only — no `enum` or namespaces; type annotations are advisory, the code runs type-stripped)"
    } else {
        "the program to execute"
    };
    format!(
        "## Writing code for run_code\n\n`run_code` takes two required arguments: `code`, {program_description}, and `description`, a short summary of what the program does. The declarations below are SDK bindings for this program. A declaration does not make its name a directly callable tool; only names supplied as separate tool schemas may be called directly."
    )
}

fn render_sdk_program_instructions() -> &'static str {
    "Inside the program:\n\n- Call tools as `await tools.name(args)` — quoted access for exotic names: `tools[\"my-tool\"](args)`. Every call resolves to its declared value, which may be an Image. Tool arguments must be lossless JSON.\n- A FAILED tool call rejects with `ToolCallError`, whose `toolName` identifies the failed tool and whose `message` is human-readable — `try/catch` it to handle and continue.\n- Independent read-only calls MAY overlap under `Promise.all` (safe calls run concurrently; mutating calls run alone, in submission order). Sequence dependent work with `await`.\n- Show selected values and images with `inspect(...values)`; every other intermediate result stays out of the conversation, so extract just what you need.\n- Inspecting a tool result directly shows the text that tool call returns; for example, `inspect(await tools.read({ file_path: 'README.md' }))` prints its line-numbered content.\n\nProgram-only SDK bindings:"
}

fn accepts_example_string(schema: Option<&Value>, value: &str) -> bool {
    let Some(schema) = schema else { return false };
    schema.get("type").and_then(Value::as_str) == Some("string")
        && schema
            .get("const")
            .is_none_or(|v| v.as_str() == Some(value))
        && schema
            .get("enum")
            .and_then(Value::as_array)
            .is_none_or(|values| values.iter().any(|v| v.as_str() == Some(value)))
}

fn render_bash_example(schemas: &[ToolSdkSchema]) -> String {
    let Some(bash) = schemas.iter().find(|schema| schema.name == "bash") else {
        return String::new();
    };
    if bash.parameters.get("type").and_then(Value::as_str) != Some("object") {
        return String::new();
    }
    let empty = Vec::new();
    let required: Vec<&str> = bash
        .parameters
        .get("required")
        .and_then(Value::as_array)
        .unwrap_or(&empty)
        .iter()
        .filter_map(Value::as_str)
        .collect();
    if required
        .iter()
        .any(|name| *name != "command" && *name != "description")
    {
        return String::new();
    }
    let properties = bash.parameters.get("properties");
    let property = |name: &str| properties.and_then(|p| p.get(name));
    if !accepts_example_string(property("command"), "pwd") {
        return String::new();
    }
    let needs_description = required.contains(&"description");
    if needs_description
        && !accepts_example_string(property("description"), "Show current directory")
    {
        return String::new();
    }
    let description = if needs_description {
        "description: 'Show current directory', "
    } else {
        ""
    };
    let program = format!("inspect(await tools.bash({{ {description}command: 'pwd' }}))");
    format!(
        " When no separate `bash` schema is supplied, invoke a declared `bash` binding inside `run_code`:\n\n`run_code({{ code: \"{program}\", description: \"Show current directory\" }})`"
    )
}

/// The `sandbox_permissions` and `justification` parameters each tool family declares.
fn escalation_fields() -> [(Value, Value); 3] {
    let targets: Vec<&str> = ESCALATION_TARGETS.iter().map(|mode| mode.as_str()).collect();
    let pair = |permissions: String, justification: String| {
        (
            json!({ "type": "string", "enum": targets, "description": permissions }),
            json!({ "type": "string", "description": justification }),
        )
    };
    let retry = |subject: &str| {
        format!(
            "Required with sandbox_permissions: one sentence for the user explaining why this exact {subject} needs the wider access. Use the language of the user’s current request."
        )
    };
    [
        pair(sandbox_permissions_description("command"), retry("command")),
        pair(sandbox_permissions_description("operation"), retry("file operation")),
        pair(
            "Wider sandbox mode for this complete program execution; requires justification and approval.".into(),
            "Reason this complete program needs wider access, shown to the user for approval. Use the language of the user’s current request.".into(),
        ),
    ]
}

/// Take the standard escalation parameters out of a tool's parameters and say
/// whether it had them. Parameters of the same name that mean something else stay.
pub fn omit_sandbox_parameters(parameters: &mut Map<String, Value>) -> bool {
    let is_object = parameters.get("type").and_then(Value::as_str) == Some("object");
    let Some(properties) = parameters.get("properties").and_then(Value::as_object).filter(|_| is_object) else {
        return false;
    };
    let standard = escalation_fields().iter().any(|(permissions, justification)| {
        properties.get("sandbox_permissions") == Some(permissions)
            && properties.get("justification") == Some(justification)
    });
    if !standard {
        return false;
    }
    let escalation = |name: &str| name == "sandbox_permissions" || name == "justification";
    // Built anew, because removing from a map moves its last key forward.
    let kept: Map<String, Value> = properties
        .iter()
        .filter(|(name, _)| !escalation(name))
        .map(|(name, property)| (name.clone(), property.clone()))
        .collect();
    parameters.insert("properties".into(), Value::Object(kept));
    if let Some(mut required) = parameters.get("required").and_then(Value::as_array).cloned() {
        required.retain(|name| !name.as_str().is_some_and(escalation));
        if required.is_empty() {
            parameters.retain(|key, _| key != "required");
        } else {
            parameters.insert("required".into(), Value::Array(required));
        }
    }
    true
}

const PREAMBLE: &str = r#"```ts
type JsonValue = null | boolean | number | string | JsonValue[] | { [key: string]: JsonValue }

declare class Image { private constructor(); readonly attachmentId: string; readonly path: string; readonly width: number; readonly height: number; }

declare function inspect(...values: unknown[]): void;

declare class ToolCallError extends Error {
  readonly name: "ToolCallError";
  readonly toolName: string;
}
```"#;

fn collapse_prose(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One tool's description and the signature of its binding.
fn render_tool(schema: &ToolSdkSchema) -> String {
    let binding = if valid_identifier(&schema.name) {
        format!("tools.{}", schema.name)
    } else {
        format!("tools[{}]", render_key(&schema.name))
    };
    let params = json_schema_to_ts(&schema.parameters, 0);
    let output = if schema.name == "read_image" {
        "Image".to_owned()
    } else {
        format!(
            "{}{}",
            if schema.name == "cua" { "Image | " } else { "" },
            json_schema_to_ts(&schema.output, 0)
        )
    };
    let signature = format!("```ts\n{binding}: (args: {params}) => Promise<{output}>\n```");
    let heading = format!(
        "Available `run_code` tool `{}`:",
        collapse_prose(&schema.name).replace('`', "\\`")
    );
    let mut description = collapse_prose(&schema.description);
    if description.is_empty() {
        return format!("{heading}\n{signature}");
    }
    // A description must not open a Markdown heading or code block of its own.
    if description.starts_with('#') || description.starts_with("```") {
        description.insert(0, '\\');
    }
    format!("{heading}\n\n{description}\n{signature}")
}

/// Render the full `tools:sdk` prompt section. Tools emit in lexicographic
/// name order, making an unchanged tool set byte-identical across assemblies.
pub fn render_tools_sdk(schemas: &[ToolSdkSchema], program_format: PtcProgramFormat) -> String {
    let mut sorted = schemas.to_vec();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let mut blocks = vec![PREAMBLE.to_owned()];
    blocks.extend(sorted.iter().map(render_tool));
    format!(
        "{}{}\n\n{}\n\n{}",
        render_sdk_instructions(program_format),
        render_bash_example(&sorted),
        render_sdk_program_instructions(),
        blocks.join("\n\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    #[test]
    fn renders_nested_schema_types_and_deterministic_sdk() {
        let schema = json!({
            "type": "object",
            "properties": {
                "plain-name": { "type": "array", "items": { "oneOf": [{ "type": "string" }, { "type": "null" }] } },
                "count": { "type": "integer", "description": "Count docs" }
            },
            "required": ["count"],
            "additionalProperties": false
        });
        let ts = json_schema_to_ts(&schema, 0);
        assert!(ts.contains("\"plain-name\"?: (string | null)[];"));
        assert!(ts.contains("count: number;"));

        let sdk = render_tools_sdk(
            &[ToolSdkSchema {
                name: "bash".into(),
                description: "Run shell".into(),
                parameters: json!({
                    "type": "object",
                    "properties": { "command": { "type": "string" }, "description": { "type": "string" } },
                    "required": ["command", "description"]
                }),
                output: json!({ "type": "string" }),
            }],
            PtcProgramFormat::FunctionBody,
        );
        assert!(sdk.contains("## Writing code for run_code"));
        assert!(sdk.contains("Available `run_code` tool `bash`:\n\nRun shell\n```ts\ntools.bash: (args: {"));
        assert!(sdk.contains("run_code({ code: \"inspect(await tools.bash"));
    }

    fn tool(name: &str, description: &str, parameters: Value, output: Value) -> ToolSdkSchema {
        ToolSdkSchema { name: name.into(), description: description.into(), parameters, output }
    }

    /// Everything after the usage rules: the shared types and one part per tool.
    fn declarations(schemas: &[ToolSdkSchema]) -> String {
        let text = render_tools_sdk(schemas, PtcProgramFormat::FunctionBody);
        let (rules, declarations) = text.split_once("Program-only SDK bindings:\n\n").expect("rules");
        assert!(rules.contains(
            "- Inspecting a tool result directly shows the text that tool call returns; for example, `inspect(await tools.read({ file_path: 'README.md' }))` prints its line-numbered content."
        ));
        declarations.to_owned()
    }

    const SHARED: &str = "```ts\ntype JsonValue = null | boolean | number | string | JsonValue[] | { [key: string]: JsonValue }\n\ndeclare class Image { private constructor(); readonly attachmentId: string; readonly path: string; readonly width: number; readonly height: number; }\n\ndeclare function inspect(...values: unknown[]): void;\n\ndeclare class ToolCallError extends Error {\n  readonly name: \"ToolCallError\";\n  readonly toolName: string;\n}\n```";

    #[test]
    fn no_tool_leaves_only_the_shared_types() {
        assert_eq!(declarations(&[]), SHARED);
    }

    #[test]
    fn every_tool_has_its_own_part_sorted_by_name() {
        let open = json!({ "type": "object" });
        let parts = declarations(&[
            tool("read_image", "Look at\n  a picture.", json!({}), json!({ "type": "string" })),
            tool("cua", "# not a heading", json!({}), json!({ "type": "string" })),
            tool("my-mcp.tool", "```ts fence", open.clone(), json!({ "type": "array", "items": { "type": "string" } })),
            tool("ping", "  ", open, json!({ "type": "boolean" })),
            tool(
                "bash",
                "Run a shell command.",
                json!({ "type": "object", "properties": { "command": { "type": "string" } }, "required": ["command"] }),
                json!({ "type": "string" }),
            ),
        ]);
        let expected = [
            SHARED,
            "Available `run_code` tool `bash`:\n\nRun a shell command.\n```ts\ntools.bash: (args: {\n  command: string;\n}) => Promise<string>\n```",
            "Available `run_code` tool `cua`:\n\n\\# not a heading\n```ts\ntools.cua: (args: JsonValue) => Promise<Image | string>\n```",
            "Available `run_code` tool `my-mcp.tool`:\n\n\\```ts fence\n```ts\ntools[\"my-mcp.tool\"]: (args: Record<string, JsonValue>) => Promise<string[]>\n```",
            "Available `run_code` tool `ping`:\n```ts\ntools.ping: (args: Record<string, JsonValue>) => Promise<boolean>\n```",
            "Available `run_code` tool `read_image`:\n\nLook at a picture.\n```ts\ntools.read_image: (args: JsonValue) => Promise<Image>\n```",
        ]
        .join("\n\n");
        assert_eq!(parts, expected);
    }

    #[test]
    fn standard_escalation_parameters_are_left_out() {
        let (permissions, justification) = escalation_fields()[0].clone();
        let parameters = |justification: &Value| {
            json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" },
                    "justification": justification,
                    "sandbox_permissions": permissions,
                },
                "required": ["command"],
            })
            .as_object()
            .expect("object")
            .clone()
        };
        let mut standard = parameters(&justification);
        assert!(omit_sandbox_parameters(&mut standard));
        assert_eq!(
            Value::Object(standard),
            json!({ "type": "object", "properties": { "command": { "type": "string" } }, "required": ["command"] })
        );
        let other = parameters(&json!({ "type": "string", "description": "Why the order is wanted" }));
        let mut kept = other.clone();
        assert!(!omit_sandbox_parameters(&mut kept));
        assert_eq!(kept, other);
    }
}
