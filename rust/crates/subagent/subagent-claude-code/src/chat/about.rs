//! What Claude Code says about itself when it starts: whether somebody is signed
//! in, and which models and commands it offers. Asking sends nothing to
//! Anthropic's models.

use std::time::Duration;

use dsh_prelude::serde::{Deserialize, Serialize};
use dsh_prelude::serde_json::Value;
use tokio::sync::mpsc::UnboundedReceiver;
use uuid::Uuid;

use super::{
    process::{Conversation, Process, Start},
    session::Place,
    wire::{self, Received},
};

const ANSWER: Duration = Duration::from_secs(20);
/// How long the context windows of all models may take. Claude Code knows them.
const WINDOWS: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct About {
    pub signed_in: bool,
    pub models: Vec<Model>,
    /// Its own commands, and the commands and skills of the person and the folder.
    pub commands: Vec<Command>,
}

/// Something that a message beginning with `/name` runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "dsh_prelude::serde")]
pub struct Model {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    /// Its effort levels, the lowest first.
    pub efforts: Vec<String>,
    /// How many tokens a conversation with it can hold, as far as Claude Code
    /// tells.
    pub context_window: Option<u64>,
}

/// Claude Code without a conversation, to be asked about itself.
pub(super) fn alone(place: Place) -> Start {
    Start {
        helper: place.helper,
        program: place.program,
        environment: place.environment,
        folder: place.folder,
        title: None,
        folders: Vec::new(),
        instructions: None,
        conversation: Conversation::None,
        model: "default".to_owned(),
        effort: None,
        ultracode: None,
        permission_mode: "default".to_owned(),
        tool_server: None,
    }
}

pub async fn about(place: Place) -> Result<About, String> {
    let (process, mut messages) =
        Process::start(&alone(place)).map_err(|error| error.to_string())?;
    let answer = ask(&process, &mut messages, wire::initialize);
    let mut answer = tokio::time::timeout(ANSWER, answer)
        .await
        .unwrap_or_else(|_| Err("Claude Code did not answer.".to_owned()))
        .map(|answer| read(&answer));
    if let Ok(about) = &mut answer {
        let windows = async {
            for model in &mut about.models {
                model.context_window = context_window(&process, &mut messages, &model.id).await;
            }
        };
        // A model without its window can be used all the same.
        let _ = tokio::time::timeout(WINDOWS, windows).await;
    }
    process.finish().await;
    answer
}

/// Sends a request to Claude Code and waits for its answer.
pub(super) async fn ask(
    process: &Process,
    messages: &mut UnboundedReceiver<Received>,
    make: impl FnOnce(&str) -> Value,
) -> Result<Value, String> {
    let own = Uuid::new_v4().to_string();
    process.send(make(&own));
    while let Some(message) = messages.recv().await {
        if let Received::Answer { request, outcome } = message
            && request == own
        {
            return outcome;
        }
    }
    Err("Claude Code ended before it answered.".to_owned())
}

/// `None` when Claude Code refuses the model or does not know the question.
async fn context_window(
    process: &Process,
    messages: &mut UnboundedReceiver<Received>,
    model: &str,
) -> Option<u64> {
    let chosen = ask(process, messages, |request| wire::set_model(request, model));
    chosen.await.ok()?;
    let usage = ask(process, messages, wire::context_usage).await.ok()?;
    usage["maxTokens"].as_u64().filter(|tokens| *tokens > 0)
}

fn read(answer: &Value) -> About {
    let account = &answer["account"];
    let named = |name: &str| {
        let source = account[name].as_str();
        source.is_some_and(|source| source != "none")
    };
    let models = answer["models"].as_array().into_iter().flatten();
    let commands = answer["commands"].as_array().into_iter().flatten();
    About {
        signed_in: named("tokenSource") || named("apiKeySource"),
        models: models.filter_map(model).collect(),
        commands: commands.filter_map(command).collect(),
    }
}

fn command(entry: &Value) -> Option<Command> {
    let name = entry["name"].as_str().filter(|name| !name.is_empty())?;
    // Names that begin like this are for Claude Code's own services.
    if name.starts_with('_') {
        return None;
    }
    let words = |key: &str| entry[key].as_str().and_then(|text| text.lines().next());
    let described = words("description").filter(|text| !text.is_empty());
    Some(Command {
        name: name.to_owned(),
        description: described
            .or_else(|| words("argumentHint"))
            .unwrap_or_default()
            .to_owned(),
    })
}

/// The description reads "Opus 5.6 · For complex work · $4/$20 per Mtok".
fn model(entry: &Value) -> Option<Model> {
    let id = entry["value"].as_str()?;
    let title = entry["displayName"].as_str().unwrap_or(id);
    let description = entry["description"].as_str().unwrap_or_default();
    let mut parts = description.split(" · ");
    let first = parts.next().unwrap_or_default();
    let current = first
        .split_once("(currently ")
        .and_then(|(_, rest)| rest.split_once(')'));
    let name = match current {
        Some((current, _)) if id == "default" => format!("Default ({current})"),
        _ if first.starts_with(title) => first.to_owned(),
        _ => title.to_owned(),
    };
    let efforts = entry["supportedEffortLevels"].as_array().into_iter();
    Some(Model {
        id: id.to_owned(),
        name,
        description: parts
            .next()
            .filter(|text| !text.starts_with('$'))
            .map(str::to_owned),
        efforts: efforts
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        context_window: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::process::tests::place;
    use dsh_prelude::serde_json::json;

    #[tokio::test]
    async fn claude_code_tells_the_context_window_of_each_model() {
        let folder = tempfile::tempdir().unwrap();
        let script = r#"
            say() { printf '{"type":"control_response","response":{"request_id":"sdk-%s",%s}}\n' "$1" "$2"; }
            read -r line; say 1 '"subtype":"success","response":{"models":[{"value":"opus"},{"value":"old"},{"value":"haiku"}]}'
            read -r line; say 2 '"subtype":"success","response":{}'
            read -r line; echo "$line" > asked; say 3 '"subtype":"success","response":{"maxTokens":1000000}'
            read -r line; say 4 '"subtype":"error","error":"no such model"'
            read -r line; say 5 '"subtype":"success","response":{}'
            read -r line; say 6 '"subtype":"success","response":{"maxTokens":200000}'
            read -r line"#;
        let about = about(place(folder.path(), script)).await.unwrap();
        let windows = about.models.iter().map(|model| model.context_window);
        let windows: Vec<_> = windows.collect();
        assert_eq!(windows, [Some(1_000_000), None, Some(200_000)]);
        // Anything but a summary makes Claude Code ask the API.
        let asked = std::fs::read_to_string(folder.path().join("asked")).unwrap();
        assert!(asked.contains(r#""detail":"summary""#), "{asked}");
    }

    #[test]
    fn the_start_answer_names_the_models_the_commands_and_the_login() {
        let mut answer = json!({
            "models": [
                { "value": "default", "displayName": "Default (recommended)",
                  "description": "Use the default model (currently Opus 5.6) · $4/$20 per Mtok",
                  "supportedEffortLevels": ["low", "max"] },
                { "value": "fable", "displayName": "Fable",
                  "description": "Fable 5.2 · For your toughest challenges · $8/$40 per Mtok" },
                { "value": "own/model", "displayName": "My model", "description": "Custom model" },
            ],
            "account": { "tokenSource": "none", "apiProvider": "firstParty" },
            "commands": [
                { "name": "hello", "description": "Say hello (project)\nand more", "argumentHint": "<name>" },
                { "name": "fix", "description": "", "argumentHint": "<issue>" },
                { "name": "__remote-workflow", "description": "Run it", "argumentHint": "" },
            ],
        });
        let about = read(&answer);
        assert!(!about.signed_in);
        let names: Vec<_> = about
            .models
            .iter()
            .map(|model| model.name.as_str())
            .collect();
        assert_eq!(names, ["Default (Opus 5.6)", "Fable 5.2", "My model"]);
        assert_eq!(about.models[0].efforts, ["low", "max"]);
        assert_eq!(about.models[0].description, None);
        let commands = about.commands.iter();
        let commands: Vec<_> = commands
            .map(|command| format!("/{} {}", command.name, command.description))
            .collect();
        assert_eq!(commands, ["/hello Say hello (project)", "/fix <issue>"]);
        let what = about.models[1].description.as_deref();
        assert_eq!(what, Some("For your toughest challenges"));

        answer["account"]["tokenSource"] = json!("claude.ai");
        assert!(read(&answer).signed_in);
        answer["account"] = json!({ "tokenSource": "none", "apiKeySource": "ANTHROPIC_API_KEY" });
        assert!(read(&answer).signed_in);
    }
}
