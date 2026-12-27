//! The Remote methods plugins offer, as the Host sees them: which endpoints
//! exist, and the calls it passes on for the app's page.
//!
//! The worker reports the set whenever it changes. The Host keeps the last
//! report while an idle worker is stopped, so an endpoint nobody offers is
//! answered without starting it, and a known one restarts it.

use std::collections::{HashMap, HashSet};

use dsh_prelude::serde::Deserialize;
use dsh_prelude::serde_json::{self, Map, Value};
use dsh_prelude::tokio::sync::watch;

use super::{JsBridgeError, NodeJsBridge};

/// What the Host knows of one endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginEndpoint {
    /// A running plugin offers it.
    Live,
    /// Its strict definition was withdrawn during this run of the app.
    Withdrawn,
}

#[derive(Debug, Default)]
pub(super) struct RemoteEndpoints {
    /// The activation that offers each endpoint; empty if its row is not running.
    live: HashMap<String, String>,
    strict: HashSet<String>,
    /// Every endpoint that had a strict definition; only grows.
    defined: HashSet<String>,
    /// The app's own endpoints that a plugin answers in its place, with the
    /// activation: its patch moved the Gateway's row into a realm.
    stand_ins: watch::Sender<HashMap<String, String>>,
}

#[derive(Deserialize)]
struct Report {
    live: HashMap<String, String>,
    strict: HashSet<String>,
    #[serde(default, rename = "standIns")]
    stand_ins: HashMap<String, String>,
}

impl RemoteEndpoints {
    pub fn report(&mut self, frame: Value) {
        let Ok(Report { live, strict, stand_ins }) = serde_json::from_value(frame) else {
            return;
        };
        self.defined.extend(strict.iter().cloned());
        (self.live, self.strict) = (live, strict);
        self.set_stand_ins(|now| *now = stand_ins);
    }

    fn set_stand_ins(&self, change: impl FnOnce(&mut HashMap<String, String>)) {
        self.stand_ins.send_if_modified(|now| {
            let before = now.clone();
            change(now);
            *now != before
        });
    }

    /// The strict definitions a restarted worker should come to have again.
    pub fn definitions(&self) -> Vec<&String> {
        self.strict.iter().filter(|endpoint| self.live.contains_key(*endpoint)).collect()
    }

    /// The plugins ended with their process.
    pub fn forget_run(&mut self) {
        self.live.clear();
        self.set_stand_ins(HashMap::clear);
    }

    /// One plugin ended, perhaps while the worker is stopped and reports nothing.
    pub fn forget_activation(&mut self, activation: &str) {
        self.live.retain(|_, owner| owner != activation);
        self.set_stand_ins(|now| now.retain(|_, owner| owner != activation));
    }

    fn state(&self, endpoint: &str) -> Option<PluginEndpoint> {
        if self.live.contains_key(endpoint) {
            return Some(PluginEndpoint::Live);
        }
        self.defined.contains(endpoint).then_some(PluginEndpoint::Withdrawn)
    }
}

/// One byte value of a result; `data` is base64 and `path` holds `null` in the JSON.
#[derive(Debug, Deserialize)]
pub struct PageBytes {
    pub path: Vec<Value>,
    pub data: String,
}

#[derive(Debug, Deserialize)]
pub struct PageFailure {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub details: Map<String, Value>,
}

/// The worker's answer to one page operation. `json` is absent for `undefined`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PageReply {
    pub json: Option<String>,
    pub attachments: Vec<PageBytes>,
    pub stream_id: Option<String>,
    pub done: bool,
    pub error: Option<PageFailure>,
    /// The worker run that answered.
    #[serde(skip)]
    pub run: u64,
}

impl NodeJsBridge {
    /// Whether a plugin offers, or offered, `endpoint`. Never starts the worker.
    pub fn plugin_endpoint(&self, endpoint: &str) -> Option<PluginEndpoint> {
        self.idle_state().remote_endpoints.state(endpoint)
    }

    /// The endpoints of the app that plugins answer in its place, with the
    /// activation that does. Never starts the worker.
    pub fn stand_ins(&self) -> watch::Receiver<HashMap<String, String>> {
        self.idle_state().remote_endpoints.stand_ins.subscribe()
    }

    /// Run one `PAGE_OPERATIONS` entry of the worker. An operation on an open
    /// stream names the worker run that opened it, as another run may have
    /// given the same id to another stream.
    pub async fn page_remote(&self, params: Value, run: Option<u64>) -> Result<PageReply, JsBridgeError> {
        let (reply, run) = self.running_worker_call("invokeRemote", params, run).await?;
        let reply = serde_json::from_value::<PageReply>(reply).map_err(|error| JsBridgeError::RuntimeTransport {
            message: format!("invalid page call reply: {error}"),
        })?;
        Ok(PageReply { run, ..reply })
    }
}
