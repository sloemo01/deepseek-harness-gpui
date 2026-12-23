//! Voice calls made on this computer: the calls of the composer's voice button,
//! and the tool an agent ends a call with (voice-tools.js).
use super::{codex_tools::Bindings, *};
use dsh_experimental_codex_remote::{bridge::Bridge, voice::offer::Offer};
use dsh_experimental_codex_subscription::preferences::status;
use std::sync::OnceLock;

/// The bridge that runs the calls; empty until the backend is complete.
pub(super) type Calls = Arc<OnceLock<Bridge>>;

pub(super) const METHODS: &[&str] = &["voice/start", "voice/stop", "voice/status", "voice/playback"];
const TOOL: &str = "end_voice_call";

type Refusal = (&'static str, &'static str);

/// One call of the composer. The text of a refusal is for the log: the window
/// has its own words for each code.
pub(super) async fn rpc(
    bridge: &Bridge, profile: &Value, method: &str, payload: &Value, stop: &TokioCancellationToken,
) -> Result<Value, Refusal> {
    const INVALID: Refusal = ("invalid-input", "Invalid voice request");
    let voice = bridge.voice().ok_or(("unavailable", "Voice is unavailable"))?;
    let id = payload["sessionId"].as_str().filter(|id| (1..=512).contains(&id.encode_utf16().count())).ok_or(INVALID)?;
    match method {
        "voice/start" => {
            let settings = status(profile, None);
            if settings["voiceCall"] != "on" {
                return Err(("unavailable", "Voice is turned off"));
            }
            let text = |value: &Value| value.as_str().unwrap_or("").to_owned();
            let (sdp, name, language) =
                (text(&payload["sdp"]), text(&settings["voiceVoice"]), text(&settings["voiceLanguage"]));
            let offer = Offer { sdp: &sdp, voice: &name, language: &language };
            let answer = bridge.start_voice(id, &offer, stop).await.map_err(|error| {
                tracing::warn!("codex-subscription: the voice call could not start: {}", error.message());
                ("operation-error", "Could not start the voice call")
            })?;
            Ok(json!({ "answer": answer }))
        }
        "voice/stop" => {
            voice.stop(id);
            Ok(json!({}))
        }
        "voice/status" => Ok(voice.status(id)),
        "voice/playback" => match payload["state"].as_str() {
            Some("playing") => Ok(json!({})),
            Some("waiting") => {
                voice.played(id);
                Ok(json!({}))
            }
            _ => Err(INVALID),
        },
        _ => Err(INVALID),
    }
}

pub(super) fn end(calls: &Calls, id: Option<&str>) -> Value {
    let voice = calls.get().and_then(Bridge::voice);
    let ended = voice.zip(id).is_some_and(|(voice, id)| voice.here(id) && voice.finish(id));
    let message = if ended {
        "The voice call is ending; it closes once the voice has finished speaking. Say a short goodbye."
    } else {
        "There is no voice call running in this conversation."
    };
    json!({ "ended": ended, "message": message })
}
/// Offer the tool to an agent for as long as its conversation has a call.
pub(super) fn register(registry: &ToolRegistry, calls: &Calls) -> Result<Bindings, String> {
    if registry.get(TOOL, None).is_some() {
        return Ok(vec![]);
    }
    let live = calls.clone();
    let definition = define_tool(DefineToolOptions {
        name: TOOL.into(),
        description: "End the current voice call. The user is talking to you through a live voice call, so a message that is or ends with a farewell (bye, goodbye, 拜拜, 再见, I am leaving, 先走了) or asks to end the call is a request to end it: call this tool, then say a short goodbye. The words may be rough or have a little more after them. Stopping work, stopping speech or pausing does not end a call. Never call it from a text conversation.".into(),
        parameters: json!({}),
        output_schema: json!({"type":"object","additionalProperties":true}),
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: Some(Arc::new(|_| false)),
        render: Arc::new(|_, value| {
            let text = value["message"].as_str().unwrap_or("").to_owned();
            Ok(vec![ContentBlock::Text { text, extra: Default::default() }])
        }),
        presentation_meta: None,
        execute: Arc::new(move |_, exec| {
            let answer = end(&live, exec.agent.as_ref().map(|agent| agent.id().to_string()).as_deref());
            Box::pin(async move { Ok(answer) })
        }),
        project_content: None,
        finalize_content: None,
        present_call: None,
        present_result: None,
    })
    .map_err(|error| error.to_string())?;
    let registration = registry.register(Arc::new(definition)).map_err(|error| error.to_string())?;
    let calls = calls.clone();
    let guard = registry.register_condition(TOOL, move |agent| {
        calls.get().and_then(Bridge::voice).is_some_and(|voice| voice.here(agent.id().as_str()))
    });
    Ok(vec![(registration, guard)])
}
