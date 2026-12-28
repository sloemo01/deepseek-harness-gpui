//! A call made on this computer: the window's WebRTC offer goes to ChatGPT, the
//! way the phone sends its own, and the answer comes back with the call's id.
use super::talk;
use crate::{
    relay::{Credentials, Net, Request},
    rpc::Fault,
};
use serde_json::{Value, json};
use std::time::Duration;
use url::Url;
use uuid::Uuid;

const CALLS: &str = "https://chatgpt.com/backend-api/wham/realtime/calls?intent=quicksilver&architecture=avas";
const WAIT: Duration = Duration::from_secs(20);
const OFFER: usize = 64 * 1024;
const MODEL: &str = "gpt-live-1.1-codex";

/// What the call is for.
pub struct Offer<'a> {
    pub sdp: &'a str,
    pub voice: &'a str,
    pub language: &'a str,
}
pub struct Made {
    pub call: String,
    /// The answer to the window's offer.
    pub sdp: String,
}

fn call_id(location: &str) -> Option<String> {
    let path = location.split(['?', '#']).next()?;
    let id = path.split('/').rfind(|part| !part.is_empty())?;
    let rest = id.strip_prefix("rtc_")?;
    let plain = rest.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    (plain && (8..=80).contains(&rest.len())).then(|| id.to_owned())
}

pub(crate) async fn make(net: &dyn Net, user_agent: &str, thread: &str, offer: &Offer<'_>) -> Result<Made, Fault> {
    if !offer.sdp.starts_with("v=0") || offer.sdp.encode_utf16().count() > OFFER {
        return Err(Fault::invalid("Invalid voice offer"));
    }
    let named = (2..=16).contains(&offer.voice.len()) && offer.voice.bytes().all(|byte| byte.is_ascii_lowercase());
    let session = json!({
        "audio": { "output": { "voice": if named { offer.voice } else { "cove" } } },
        "delegation": { "type": "client" }, "instructions": talk::instructions(offer.language), "model": MODEL,
    });
    let signed_out = || Fault::internal("ChatGPT subscription is not signed in");
    let Credentials { access, account } = net.credentials().await.ok_or_else(signed_out)?;
    let request = Request {
        method: "POST",
        url: Url::parse(CALLS).expect("a fixed address"),
        headers: vec![
            ("authorization", format!("Bearer {access}")),
            ("chatgpt-account-id", account),
            ("accept", "application/sdp, application/json".into()),
            ("openai-alpha", "quicksilver=v2".into()),
            ("session-id", Uuid::new_v4().to_string()),
            ("thread-id", thread.into()),
            ("user-agent", user_agent.into()),
        ],
        body: Some(json!({ "sdp": offer.sdp, "session": session })),
    };
    let late = |_| Fault::internal("the voice backend took too long");
    let response = tokio::time::timeout(WAIT, net.request(request)).await.map_err(late)?.map_err(Fault::internal)?;
    if !(200..300).contains(&response.status) {
        // A guess, not a documented signal: such an account may only need it.
        let hint = " (if your ChatGPT account has no two-step verification, turn it on in ChatGPT security settings and try again)";
        let hint = if response.status == 403 { hint } else { "" };
        return Err(Fault::internal(format!("the voice backend refused the call (HTTP {}){hint}", response.status)));
    }
    let call = response.location.as_deref().and_then(call_id);
    let call = call.ok_or_else(|| Fault::internal("the voice backend returned no call id"))?;
    match response.body {
        Value::String(sdp) if sdp.starts_with("v=0") => Ok(Made { call, sdp }),
        _ => Err(Fault::internal("the voice backend returned no session description")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{relay::Response, voice::Net1};

    async fn made(response: Response) -> Result<Made, Fault> {
        let net = Net1::answering(response);
        make(&net, "test/1", "t1", &Offer { sdp: "v=0 mine", voice: "maple", language: "ja" }).await
    }
    fn answer(status: u16, location: &str, body: &str) -> Response {
        Response { status, location: Some(location.into()), body: json!(body), ..Response::default() }
    }

    #[tokio::test]
    async fn a_refusal_for_want_of_verification_says_what_may_help() {
        let refused = async |status| made(answer(status, "", "denied")).await.err().unwrap().message().to_owned();
        let why = refused(403).await;
        assert!(why.contains("HTTP 403") && why.contains("two-step verification"), "{why}");
        assert!(!refused(500).await.contains("two-step"));
    }
    #[tokio::test]
    async fn only_a_session_with_its_own_call_is_taken() {
        let call = made(answer(201, "/v1/realtime/calls/rtc_abc-DEF_1?x=/no", "v=0 theirs")).await.ok().unwrap();
        assert_eq!((call.call.as_str(), call.sdp.as_str()), ("rtc_abc-DEF_1", "v=0 theirs"));
        for (location, body) in [("/calls/rtc_short", "v=0"), ("/calls/rtc_abcdefgh.x", "v=0"), ("", "v=0"), ("/calls/rtc_abcdefgh", "{}")] {
            assert!(made(answer(201, location, body)).await.is_err(), "{location} {body}");
        }
    }
    #[tokio::test]
    async fn an_offer_says_who_calls_and_how_to_speak() {
        let net = Net1::answering(answer(201, "/calls/rtc_abcdefgh", "v=0"));
        make(&net, "test/1", "t1", &Offer { sdp: "v=0 mine", voice: "../x", language: "ja" }).await.ok().unwrap();
        let sent = net.made.lock().unwrap().pop().unwrap();
        assert_eq!(sent.url.as_str(), CALLS);
        let header = |name: &str| sent.headers.iter().find(|(held, _)| *held == name).map(|(_, value)| value.as_str());
        assert_eq!((header("thread-id"), header("openai-alpha")), (Some("t1"), Some("quicksilver=v2")));
        let body = sent.body.unwrap();
        assert_eq!((&body["sdp"], &body["session"]["audio"]["output"]["voice"]), (&json!("v=0 mine"), &json!("cove")));
        assert!(body["session"]["instructions"].as_str().unwrap().contains("Japanese"));
        let long = format!("v=0{}", "x".repeat(OFFER));
        for sdp in ["", "offer", &long] {
            assert!(make(&net, "test/1", "t1", &Offer { sdp, voice: "cove", language: "auto" }).await.is_err());
        }
        assert!(net.made.lock().unwrap().is_empty());
    }
}
