//! Tools a chat seldom needs, behind one entry of the tool list.
//!
//! Every request carries the whole tool list, and it comes first, so a list
//! that grows during a chat costs the provider's cache of everything after it.
//! The list therefore stays the same for the whole chat: [`NAME`] stands for
//! the rare tools and names each of them in one line. A call through it becomes
//! a call of the tool itself before the host sees it, and later requests carry
//! it as the model wrote it.
use crate::units::u085b::{
    message::{Message, RequestMessage},
    types::{ContentBlock, StreamChunk, ToolSchema},
};
use serde_json::{Map, Value, json, value::RawValue};
use std::collections::{BTreeMap, HashMap};

pub const NAME: &str = "more_tools";

/// The tools behind [`NAME`]. What a prompt or a skill tells the model to call
/// at once does not belong here: it costs a step to read about a tool.
const RARE: [&str; 23] = [
    "cordis_inspect",
    "codex_image_generate",
    "codex_subscription_preferences",
    "enter_worktree",
    "exit_worktree",
    "github_manage",
    "github_read",
    "list_subagent_models",
    "plugin_manager",
    "schedule_create",
    "schedule_edit",
    "schedule_list",
    "schedule_view",
    "subagent_fork",
    "terminal_close",
    "terminal_list",
    "terminal_open",
    "terminal_read",
    "terminal_send",
    "terminal_signal",
    "user_terminal_list",
    "user_terminal_read",
    "workflow",
];

/// Characters of schemas below which an entry of its own is no shorter.
const WORTH: usize = 4000;
/// The longest summary of one tool.
const SUMMARY: usize = 160;
/// Where a call keeps the model's own text when [`wrapped`] would not give it.
const WRITTEN: &str = "moreToolsArguments";

pub fn is_rare(name: &str) -> bool {
    RARE.contains(&name)
}

pub const DESCRIPTION: &str = "Tools that are needed less often. To run one, give its name as `tool` and its parameters as `args`. Give only `tool` to read its full description and parameters; do that before you use one for the first time. Parameters with a ? are optional.";

pub fn parameters() -> Value {
    json!({
        "type": "object",
        "properties": {
            "tool": { "type": "string", "description": "A name from the list." },
            "args": { "type": "object", "description": "The tool's parameters. Leave it out to read about the tool." }
        },
        "required": ["tool"]
    })
}

fn fields(tool: &ToolSchema) -> Vec<&String> {
    tool.parameters.get("properties").and_then(Value::as_object).map(|fields| fields.keys().collect()).unwrap_or_default()
}

fn line(tool: &ToolSchema) -> String {
    let required = tool.parameters.get("required").and_then(Value::as_array);
    let fields: Vec<_> = fields(tool)
        .into_iter()
        .map(|field| {
            let needed = required.is_some_and(|required| required.iter().any(|name| name == field));
            format!("{field}{}", if needed { "" } else { "?" })
        })
        .collect();
    let first = tool.description.trim().lines().next().unwrap_or_default();
    let sentence = first.find(". ").map_or(first, |end| &first[..=end]);
    let summary: String = match sentence.char_indices().nth(SUMMARY) {
        Some((end, _)) => format!("{}…", sentence[..end].trim_end()),
        None => sentence.into(),
    };
    format!("\n- {}({}): {summary}", tool.name, fields.join(", "))
}

/// What the model reads about one tool before it runs it.
pub fn manual(tool: &ToolSchema) -> String {
    format!(
        "{}\n\nParameters: {}\n\nRun it with {NAME}: {{\"tool\":\"{}\",\"args\":{{…}}}}",
        tool.description,
        json!(&*tool.parameters),
        tool.name
    )
}

/// The tools a request declares, or `None` when it declares `tools` as they are.
pub fn declared(tools: &[ToolSchema]) -> Option<Vec<ToolSchema>> {
    let entry = tools.iter().find(|tool| tool.name == NAME)?;
    let (rare, mut kept): (Vec<_>, Vec<_>) = tools.iter().filter(|tool| tool.name != NAME).partition(|tool| is_rare(&tool.name));
    let size: usize = rare.iter().map(|tool| tool.description.len() + json!(&*tool.parameters).to_string().len()).sum();
    if size < WORTH {
        return Some(tools.iter().filter(|tool| tool.name != NAME).cloned().collect());
    }
    let list: String = rare.into_iter().map(line).collect();
    let entry = ToolSchema { description: format!("{}\n{list}", entry.description).into(), ..entry.clone() };
    kept.push(&entry);
    Some(kept.into_iter().cloned().collect())
}

/// What a tool costs in the estimate of a context, from the header's JSON.
pub fn declared_value(tools: &Value) -> Option<Value> {
    if !tools.as_array()?.iter().any(|tool| tool["name"] == NAME) {
        return None;
    }
    let tools: Vec<ToolSchema> = serde_json::from_value(tools.clone()).ok()?;
    serde_json::to_value(declared(&tools)?).ok()
}

fn wrapped(name: &str, arguments: &str) -> String {
    format!("{{\"tool\":\"{name}\",\"args\":{arguments}}}")
}

/// The tools one request put behind [`NAME`], and whether each runs without parameters.
pub(crate) struct Offer(HashMap<String, bool>);

/// Shorten the tool list of a request and put its earlier calls of a rare tool
/// back into the form the model wrote.
pub(crate) fn project(messages: &mut [RequestMessage], tools: &mut Option<Vec<ToolSchema>>) -> Option<Offer> {
    let all = tools.take()?;
    let Some(fewer) = declared(&all) else {
        *tools = Some(all);
        return None;
    };
    let offered = fewer.iter().any(|tool| tool.name == NAME);
    let offer = Offer(all.iter().filter(|tool| is_rare(&tool.name)).map(|tool| (tool.name.clone(), fields(tool).is_empty())).collect());
    *tools = Some(fewer);
    if !offered {
        return None;
    }
    for message in messages.iter_mut() {
        let rare = |block: &ContentBlock| matches!(block, ContentBlock::ToolCall { name, .. } if offer.0.contains_key(name));
        if !matches!(message.message(), Some(Message::Assistant { .. })) || !message.content().iter().any(rare) {
            continue;
        }
        let content = message.content().iter().cloned().map(|block| match block {
            ContentBlock::ToolCall { id, name, arguments, mut extra } if offer.0.contains_key(&name) => {
                let written = extra.remove(WRITTEN).and_then(|text| text.as_str().map(str::to_owned));
                let plain = || serde_json::from_str::<Map<String, Value>>(&arguments).is_ok().then(|| wrapped(&name, &arguments));
                match written.or_else(plain) {
                    Some(arguments) => ContentBlock::ToolCall { id, name: NAME.into(), arguments, extra },
                    None => ContentBlock::ToolCall { id, name, arguments, extra },
                }
            }
            block => block,
        });
        *message = message.with_content(content.collect());
    }
    Some(offer)
}

#[derive(serde::Deserialize)]
struct Written<'a> {
    tool: String,
    #[serde(borrow)]
    args: Option<&'a RawValue>,
}

impl Offer {
    /// The call a call of [`NAME`] stands for. `None` when it asks about a tool.
    fn meant(&self, written: &str) -> Option<(String, String)> {
        let call: Written = serde_json::from_str(written).ok()?;
        let runs_bare = *self.0.get(&call.tool)?;
        let arguments = match call.args.map(RawValue::get) {
            Some(args) if serde_json::from_str::<Map<String, Value>>(args).is_ok() => args.to_owned(),
            // Some models write an object as a string.
            Some(args) => serde_json::from_str::<String>(args).ok().filter(|args| serde_json::from_str::<Map<String, Value>>(args).is_ok())?,
            None if runs_bare => "{}".into(),
            None => return None,
        };
        Some((call.tool, arguments))
    }
}

/// Turns the calls of [`NAME`] in an answer into calls of the tools they name.
pub(crate) struct Calls {
    offer: Offer,
    /// What came of each tool call until its name is known, or until it ends
    /// when it is one of [`NAME`].
    held: BTreeMap<u64, (bool, Vec<StreamChunk>)>,
}

impl Calls {
    pub fn new(offer: Offer) -> Self {
        Self { offer, held: BTreeMap::new() }
    }

    pub fn push(&mut self, chunk: StreamChunk) -> Vec<StreamChunk> {
        match &chunk {
            StreamChunk::BlockStart { index, block_type } if block_type == "tool-call" => {
                self.held.insert(index.to_bits(), (false, vec![chunk]));
                Vec::new()
            }
            StreamChunk::ToolCallDelta { index, name, .. } => {
                let key = index.to_bits();
                let Some((ours, held)) = self.held.get_mut(&key) else { return vec![chunk] };
                let other = name.as_ref().is_some_and(|name| name != NAME);
                *ours |= name.as_ref().is_some_and(|name| name == NAME);
                held.push(chunk);
                if other && !*ours { self.held.remove(&key).map(|(_, held)| held).unwrap_or_default() } else { Vec::new() }
            }
            StreamChunk::BlockEnd { index, block: ContentBlock::ToolCall { id, name, arguments, extra } } => {
                let mut held = self.held.remove(&index.to_bits()).map(|(_, held)| held).unwrap_or_default();
                if name == NAME && let Some((tool, meant)) = self.offer.meant(arguments) {
                    let mut extra = extra.clone();
                    if wrapped(&tool, &meant) != *arguments {
                        extra.insert(WRITTEN.into(), json!(arguments));
                    }
                    held.retain(|chunk| matches!(chunk, StreamChunk::BlockStart { .. }));
                    held.push(StreamChunk::ToolCallDelta {
                        index: *index,
                        id: id.clone(),
                        name: Some(tool.clone()),
                        arguments_delta: meant.clone(),
                    });
                    let block = ContentBlock::ToolCall { id: id.clone(), name: tool, arguments: meant, extra };
                    held.push(StreamChunk::BlockEnd { index: *index, block });
                } else {
                    held.push(chunk);
                }
                held
            }
            // Nothing stays behind when an answer breaks off.
            StreamChunk::Finish { .. } => {
                let mut rest: Vec<_> = std::mem::take(&mut self.held).into_values().flat_map(|(_, held)| held).collect();
                rest.push(chunk);
                rest
            }
            _ => vec![chunk],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str, description: &str, properties: Value, required: Value) -> ToolSchema {
        let parameters = json!({ "type": "object", "properties": properties, "required": required });
        serde_json::from_value(json!({ "name": name, "description": description, "parameters": parameters })).unwrap()
    }
    fn tools() -> Vec<ToolSchema> {
        vec![
            tool(NAME, DESCRIPTION, json!({}), json!([])),
            tool("bash", "Run a command.", json!({ "command": {} }), json!(["command"])),
            tool("workflow", &format!("Run a workflow. {}", "More. ".repeat(800)), json!({ "script": {}, "args": {} }), json!(["script"])),
            tool("terminal_list", "List terminals", json!({}), json!([])),
        ]
    }
    fn call(name: &str, arguments: &str) -> ContentBlock {
        ContentBlock::ToolCall { id: "c1".into(), name: name.into(), arguments: arguments.into(), extra: Map::new() }
    }
    fn history(blocks: Vec<ContentBlock>) -> RequestMessage {
        serde_json::from_value(json!({
            "id": "m1", "role": "assistant", "content": blocks,
            "source": { "type": "model", "provider": "p", "model": "m" },
        }))
        .unwrap()
    }
    /// What the host gets for one call, in two deltas.
    fn heard(name: &str, arguments: &str) -> Vec<StreamChunk> {
        let mut calls = Calls::new(project(&mut [], &mut Some(tools())).unwrap());
        let (first, rest) = arguments.split_at(arguments.len() / 2);
        let delta = |name: Option<&str>, text: &str| StreamChunk::ToolCallDelta {
            index: 1.0, id: "c1".into(), name: name.map(Into::into), arguments_delta: text.into(),
        };
        [
            StreamChunk::BlockStart { index: 1.0, block_type: "tool-call".into() },
            delta(Some(name), first),
            delta(None, rest),
            StreamChunk::BlockEnd { index: 1.0, block: call(name, arguments) },
        ]
        .into_iter()
        .flat_map(|chunk| calls.push(chunk))
        .collect()
    }
    fn ended(chunks: &[StreamChunk]) -> ContentBlock {
        match chunks.last() {
            Some(StreamChunk::BlockEnd { block, .. }) => block.clone(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rare_tools_are_one_line_each() {
        let fewer = declared(&tools()).unwrap();
        let names: Vec<_> = fewer.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(names, ["bash", NAME]);
        let text = fewer[1].description.to_string();
        assert!(text.starts_with(DESCRIPTION));
        assert!(text.ends_with("\n- workflow(script, args?): Run a workflow.\n- terminal_list(): List terminals"), "{text}");
        assert_eq!(declared_value(&json!(tools())), Some(json!(fewer)));
        // Without the entry the host offers nothing behind it, and a few small tools stay as they are.
        assert!(declared(&tools()[1..]).is_none() && declared_value(&json!(tools()[1..])).is_none());
        let small = [tools()[0].clone(), tools()[1].clone(), tools()[3].clone()];
        assert_eq!(declared(&small).unwrap(), small[1..]);
        assert!(project(&mut [], &mut Some(small.to_vec())).is_none());
    }

    #[test]
    fn a_call_becomes_the_tools_own_and_goes_back_as_it_was() {
        for (written, name, arguments) in [
            (r#"{"tool":"workflow","args":{"script":"a \"b\"", "args":{}}}"#, "workflow", r#"{"script":"a \"b\"", "args":{}}"#),
            (r#"{ "args": {"script":"x"}, "tool": "workflow" }"#, "workflow", r#"{"script":"x"}"#),
            (r#"{"tool":"workflow","args":"{\"script\":1}"}"#, "workflow", r#"{"script":1}"#),
            (r#"{"tool":"terminal_list"}"#, "terminal_list", "{}"),
        ] {
            let chunks = heard(NAME, written);
            assert_eq!(chunks.len(), 3);
            assert!(matches!(&chunks[1], StreamChunk::ToolCallDelta { name: Some(tool), arguments_delta, .. } if tool == name && arguments_delta == arguments));
            let block = ended(&chunks);
            assert!(matches!(&block, ContentBlock::ToolCall { name: tool, arguments: text, .. } if tool == name && text == arguments), "{block:?}");
            let mut messages = [history(vec![block])];
            project(&mut messages, &mut Some(tools())).unwrap();
            assert_eq!(messages[0].content(), [call(NAME, written)]);
        }
        // A question about a tool, and a tool from the list, stay what they are.
        for (name, written) in [(NAME, r#"{"tool":"workflow"}"#), (NAME, r#"{"tool":"bash","args":{}}"#), (NAME, "{"), ("bash", r#"{"command":"ls"}"#)] {
            let chunks = heard(name, written);
            assert_eq!((chunks.len(), ended(&chunks)), (4, call(name, written)));
        }
        // A chat from before this entry existed.
        let mut messages = [history(vec![call("workflow", r#"{"script":"x"}"#), call("workflow", "{"), call("bash", "{}")])];
        project(&mut messages, &mut Some(tools())).unwrap();
        let expected = [call(NAME, r#"{"tool":"workflow","args":{"script":"x"}}"#), call("workflow", "{"), call("bash", "{}")];
        assert_eq!(messages[0].content(), expected);
    }

    #[test]
    fn an_answer_that_breaks_off_keeps_what_came() {
        let mut calls = Calls::new(project(&mut [], &mut Some(tools())).unwrap());
        assert!(calls.push(StreamChunk::BlockStart { index: 0.0, block_type: "tool-call".into() }).is_empty());
        let finish = StreamChunk::Finish { reason: crate::units::u085b::types::FinishReason::Stop, replay_state: None };
        assert_eq!(calls.push(finish).len(), 2);
    }
}
