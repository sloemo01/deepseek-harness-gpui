//! One answer of Claude outside every chat, such as a title.

use dsh_prelude::serde_json::json;
use uuid::Uuid;

use super::{
    process::{Conversation, Process, Start},
    session::Place,
    wire::{self, Received},
};

/// The smallest model of an account, by the name every version knows.
pub const SMALL: &str = "haiku";

/// What `model` answers to `message` with the instructions of `place`. It has no
/// tools, and Claude Code keeps nothing of it. Dropping the future ends it.
pub async fn once(
    place: Place,
    model: String,
    effort: Option<String>,
    message: String,
) -> Result<String, String> {
    let start = Start {
        helper: place.helper,
        program: place.program,
        environment: place.environment,
        folder: place.folder,
        // Without one Claude Code asks Claude for a title too.
        title: Some("DSH".to_owned()),
        folders: Vec::new(),
        instructions: place.instructions,
        conversation: Conversation::Once,
        model,
        effort,
        ultracode: None,
        permission_mode: "dontAsk".to_owned(),
        tool_server: None,
    };
    let (process, mut messages) = Process::start(&start).map_err(|error| error.to_string())?;
    let content = json!({ "type": "text", "text": message });
    process.send(wire::user(&Uuid::new_v4().to_string(), vec![content]));
    let mut refused = None;
    while let Some(message) = messages.recv().await {
        match message {
            // Its end repeats this without a reason that says more.
            Received::Failed { text, .. } => refused = Some(text),
            Received::Ended(ended) => {
                return match refused {
                    Some(refused) => Err(refused),
                    None if ended.is_error => Err(ended.text),
                    None => Ok(ended.text),
                };
            }
            _ => {}
        }
    }
    Err(refused.unwrap_or_else(|| "Claude Code ended before it answered.".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::process::tests::place;

    #[tokio::test]
    async fn the_answer_is_the_last_reply_and_a_refusal_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let ask = async |script: &str| {
            let place = place(
                folder.path(),
                &format!("read -r start; read -r message\n{script}"),
            );
            once(place, SMALL.to_owned(), None, "Name this.".to_owned()).await
        };
        let answer = ask(r#"echo '{"type":"result","is_error":false,"result":"A name"}'"#).await;
        assert_eq!(answer, Ok("A name".to_owned()));
        let answer = ask(r#"echo '{"type":"result","is_error":true,"result":"No credit"}'"#).await;
        assert_eq!(answer, Err("No credit".to_owned()));
        let answer = ask("exit 0").await;
        assert_eq!(
            answer,
            Err("Claude Code ended before it answered.".to_owned())
        );
    }
}
