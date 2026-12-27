//! What phone remote control takes from the subscription: its sign-in and its
//! way out to ChatGPT, its models, and a chat's speed (index.js:556-615).
use crate::provider::Subscription;
use async_trait::async_trait;
use dsh_experimental_codex_remote::{
    bridge::{Hold, Model},
    relay::{Credentials, Frame, Net, Refusal, Request, Response, Socket},
};
use dsh_llm_llm::units::u085b::types::ModelModality;
use futures::{SinkExt, StreamExt};
use reqwest::{Method, StatusCode, header::HeaderMap};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Message,
        handshake::{client::generate_key, derive_accept_key},
        protocol::Role,
    },
};
use url::Url;

/// The most an answer of the relay's own service may hold.
const ANSWER: usize = 4 * 1024 * 1024;

/// Speeds that hold for a while instead of a chat's own, with who set them.
#[derive(Clone, Default)]
pub(crate) struct Held(Arc<Mutex<HashMap<String, (Arc<()>, String)>>>);
impl Held {
    fn with<T>(&self, use_it: impl FnOnce(&mut HashMap<String, (Arc<()>, String)>) -> T) -> T {
        use_it(&mut self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }
    /// Put the held speed of `session` into its settings.
    pub fn apply(&self, session: Option<&str>, settings: &mut Value) {
        if let Some(speed) = session.and_then(|id| self.with(|held| Some(held.get(id)?.1.clone()))) {
            settings["speedMode"] = json!(speed);
        }
    }
    fn hold(&self, session: &str, speed: &str) -> Hold {
        struct Guard(Held, String, Arc<()>);
        impl Drop for Guard {
            fn drop(&mut self) {
                // A later one may hold it by now.
                self.0.with(|held| {
                    if held.get(&self.1).is_some_and(|(owner, _)| Arc::ptr_eq(owner, &self.2)) {
                        held.remove(&self.1);
                    }
                });
            }
        }
        let owner = Arc::new(());
        self.with(|held| held.insert(session.into(), (owner.clone(), speed.into())));
        Box::new(Guard(self.clone(), session.into(), owner))
    }
}

impl Subscription {
    /// What a phone shows of a model.
    pub fn remote_model(&self, id: &str) -> Option<Model> {
        let model = self.known_model(id)?;
        Some(Model {
            images: model.input.contains(&ModelModality::Image),
            tiers: model.service_tiers.iter().map(|tier| json!(tier)).collect(),
            upgrade: model.upgrade_to.map(|next| (next, model.retirement_at)),
        })
    }
    /// The speed `session` is set to.
    pub fn speed_set(&self, session: &str) -> Option<String> {
        let settings = self.settings_of(Some(session));
        let speed = settings["speedMode"].as_str().or(settings["defaultSpeed"].as_str());
        Some(speed.unwrap_or("standard").to_owned())
    }
    /// Use `speed` in `session` until the result is dropped.
    pub fn hold_speed(&self, session: &str, speed: &str) -> Option<Hold> {
        matches!(speed, "standard" | "fast" | "ultrafast").then(|| self.held.hold(session, speed))
    }
}

/// A refusal's reason, without the address, which can name a client.
fn reason(error: reqwest::Error) -> String {
    error.without_url().to_string()
}
fn headers(list: Vec<(&'static str, String)>) -> Result<HeaderMap, String> {
    list.into_iter()
        .map(|(name, value)| {
            let mut value = reqwest::header::HeaderValue::try_from(value).map_err(|_| "invalid header")?;
            value.set_sensitive(matches!(name, "authorization" | "chatgpt-account-id"));
            Ok((reqwest::header::HeaderName::from_static(name), value))
        })
        .collect()
}
fn retry_after(response: &reqwest::Response) -> Option<String> {
    Some(response.headers().get("retry-after")?.to_str().ok()?.to_owned())
}

#[async_trait]
impl Net for Subscription {
    async fn credentials(&self) -> Option<Credentials> {
        let access = self.accounts.active().await.ok()?;
        Some(Credentials { access: access.token, account: access.account_id })
    }
    async fn request(&self, request: Request) -> Result<Response, String> {
        let method = Method::from_bytes(request.method.as_bytes()).map_err(|_| "invalid method")?;
        let mut call = self.client.request(method, request.url).headers(headers(request.headers)?);
        if let Some(body) = &request.body {
            call = call.json(body);
        }
        let mut response = call.send().await.map_err(reason)?;
        let (status, retry_after) = (response.status().as_u16(), retry_after(&response));
        let location = response.headers().get("location").and_then(|value| value.to_str().ok()).map(str::to_owned);
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(reason)? {
            if bytes.len() + chunk.len() > ANSWER {
                return Err("the answer is too large".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        let body = serde_json::from_slice(&bytes).ok();
        let text = || String::from_utf8(bytes).ok().filter(|text| !text.is_empty()).map(Value::String);
        Ok(Response { status, retry_after, location, body: body.or_else(text).unwrap_or_default() })
    }
    async fn connect(&self, url: Url, list: Vec<(&'static str, String)>) -> Result<Socket, Refusal> {
        let refuse = |message: String| Refusal { status: None, retry_after: None, message };
        let client = crate::sockets::CLIENT.as_ref().ok_or_else(|| refuse("no connection is possible".into()))?;
        // The client speaks HTTP; the upgrade makes a socket of it.
        let mut address = url;
        let scheme = if address.scheme() == "ws" { "http" } else { "https" };
        if matches!(address.scheme(), "ws" | "wss") {
            let text = address.as_str().replacen(address.scheme(), scheme, 1);
            address = Url::parse(&text).map_err(|_| refuse("invalid address".into()))?;
        }
        let key = generate_key();
        let response = client
            .get(address)
            .headers(headers(list).map_err(refuse)?)
            .header("connection", "Upgrade")
            .header("upgrade", "websocket")
            .header("sec-websocket-version", "13")
            .header("sec-websocket-key", &key)
            .send()
            .await
            .map_err(|error| refuse(reason(error)))?;
        if response.status() != StatusCode::SWITCHING_PROTOCOLS {
            let status = response.status().as_u16();
            return Err(Refusal {
                status: Some(status),
                retry_after: retry_after(&response),
                message: format!("the connection was refused (HTTP {status})"),
            });
        }
        let accepted = response.headers().get("sec-websocket-accept").and_then(|value| value.to_str().ok());
        if accepted != Some(derive_accept_key(key.as_bytes()).as_str()) {
            return Err(refuse("the connection was not accepted".into()));
        }
        let upgraded = response.upgrade().await.map_err(|error| refuse(reason(error)))?;
        let (out, frames) = WebSocketStream::from_raw_socket(upgraded, Role::Client, None).await.split();
        let out = out.sink_map_err(|error: tokio_tungstenite::tungstenite::Error| error.to_string()).with(
            |frame: Frame| async move {
                Ok::<_, String>(match frame {
                    Frame::Text(text) => Message::Text(text.into()),
                    Frame::Ping => Message::Ping(Default::default()),
                    Frame::Pong => Message::Pong(Default::default()),
                })
            },
        );
        let frames = frames.filter_map(|frame| async move {
            match frame {
                Ok(Message::Text(text)) => Some(Ok(Frame::Text(text.as_str().to_owned()))),
                Ok(Message::Ping(_)) => Some(Ok(Frame::Ping)),
                Ok(Message::Pong(_)) => Some(Ok(Frame::Pong)),
                Ok(Message::Close(_)) => Some(Err("the connection was closed".into())),
                Ok(_) => None,
                Err(error) => Some(Err(error.to_string())),
            }
        });
        Ok(Socket { out: Box::pin(out), frames: Box::pin(frames) })
    }
    async fn upload(&self, url: Url, list: Vec<(&'static str, String)>, data: Vec<u8>) -> Result<u16, String> {
        let response = self.client.put(url).headers(headers(list)?).body(data).send().await.map_err(reason)?;
        Ok(response.status().as_u16())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_speed_is_the_last_ones_and_ends_with_it() {
        let held = Held::default();
        let speed = |id: &str| {
            let mut settings = json!({"speedMode": "standard"});
            held.apply(Some(id), &mut settings);
            settings["speedMode"].as_str().unwrap().to_owned()
        };
        let first = held.hold("a", "fast");
        let second = held.hold("a", "ultrafast");
        assert_eq!((speed("a"), speed("b")), ("ultrafast".into(), "standard".into()));
        drop(first);
        assert_eq!(speed("a"), "ultrafast");
        drop(second);
        assert_eq!(speed("a"), "standard");
    }
}
