//! Plugins that check or prepare a chat's working directory before it is used.
//!
//! The original's `working-directory/access` chain ends in the check and the
//! commit of the directory. That end stays in the Host; the plugins' listeners
//! run around it in the worker, and only while one of them listens.
use std::sync::{Arc, Mutex, OnceLock, Weak};

use dsh_cordis::Runtime;
use dsh_cordis::js_bridge::{JsBridge, JsBridgeError, JsToolInvocationHost, NodeJsBridge};
use dsh_prelude::serde_json::{Value, json};
use dsh_prelude::{async_trait, tokio, uuid};
use dsh_session_working_directory::units::u030c::{
    AccessChain, AccessRequest, HarnessError, HostFsFacade, WorkingDirectoryConfig, WorkingDirectoryService,
};

pub use dsh_session_working_directory::plugin::{launch_directory, set_launch_directory};

/// The event's name in the original.
const EVENT: &str = "working-directory/access";

/// The service of the Host's own tools, where the composed one runs in the worker.
pub(super) fn own_directories() -> Arc<WorkingDirectoryService> {
    static OWN: OnceLock<Arc<WorkingDirectoryService>> = OnceLock::new();
    OWN.get_or_init(|| {
        WorkingDirectoryService::new(
            Arc::new(HostFsFacade),
            WorkingDirectoryConfig::default(),
            launch_directory,
            None,
        )
        .expect("the process directory is absolute")
    })
    .clone()
}

/// Ask the plugins of `bridge` before a chat's directory is used or changed.
pub fn install_directory_access(bridge: &Arc<NodeJsBridge>, runtime: &Runtime) {
    let composed = runtime.get::<WorkingDirectoryService>("workingDirectory");
    for service in composed.into_iter().chain([own_directories()]) {
        let bridge = Arc::downgrade(bridge);
        // The listener lives as long as the service.
        let _keep = service.on_access(Arc::new(move |request, chain| {
            let bridge: Weak<NodeJsBridge> = bridge.clone();
            Box::pin(async move {
                match bridge.upgrade().filter(|bridge| bridge.listens_to(EVENT)) {
                    Some(bridge) => ask(&bridge, request, chain).await,
                    None => chain.next().await,
                }
            })
        }));
    }
}

async fn ask(bridge: &NodeJsBridge, request: AccessRequest, chain: AccessChain) -> Result<String, HarnessError> {
    let input = json!({ "agentId": request.agent.session().id(), "path": request.path });
    let rest = Arc::new(Rest { chain: Mutex::new(Some(chain)), failure: Mutex::default() });
    let call = format!("{EVENT}:{}", uuid::Uuid::new_v4());
    let answer = bridge.invoke_waterfall(&call, EVENT, input, Value::Null, Some(rest.clone()));
    tokio::pin!(answer);
    let answer = tokio::select! {
        answer = &mut answer => answer,
        () = request.signal.wait_aborted() => {
            let _ = bridge.abort_invocation(&call, None).await;
            return Err(request.signal.check().err().unwrap_or_else(|| HarnessError::plain("the access was cancelled")));
        }
    };
    match answer {
        Ok(Value::String(directory)) => Ok(directory),
        Ok(_) => Err(HarnessError::plain(format!("a plugin returned no directory from {EVENT}"))),
        Err(JsBridgeError::CallbackFailed { message, identity }) => {
            let own = rest.failure.lock().expect("directory failure poisoned").take();
            Err(match (own, identity) {
                (Some(own), _) if own.message == message => own,
                (_, Some((name, code))) => HarnessError::coded(name, message, code),
                (_, None) => HarnessError::plain(message),
            })
        }
        // The worker went away. Nothing was refused, so the Host's own check
        // decides, unless it already ran.
        Err(error) => match rest.take() {
            Some(chain) => {
                dsh_prelude::tracing::warn!("plugins did not take part in {EVENT}: {error}");
                chain.next().await
            }
            None => Err(HarnessError::plain(format!("{EVENT} failed: {error}"))),
        },
    }
}

/// The chain after the plugins, run at most once.
struct Rest {
    chain: Mutex<Option<AccessChain>>,
    failure: Mutex<Option<HarnessError>>,
}

impl Rest {
    fn take(&self) -> Option<AccessChain> {
        self.chain.lock().expect("directory chain poisoned").take()
    }
}

#[async_trait]
impl JsToolInvocationHost for Rest {
    async fn invoke_service(&self, service: &str, method: &str, _args: Value) -> Result<Value, String> {
        if (service, method) != ("workingDirectory", "next") {
            return Err(format!("{service}.{method} is not available to {EVENT} listeners"));
        }
        let chain = self.take().ok_or("next() called multiple times")?;
        Ok(match chain.next().await {
            Ok(directory) => json!({ "directory": directory }),
            Err(error) => {
                let mut facts = json!({ "name": error.name, "message": error.message });
                if !error.code.is_empty() {
                    facts["code"] = json!(error.code);
                }
                *self.failure.lock().expect("directory failure poisoned") = Some(error);
                json!({ "error": facts })
            }
        })
    }
}

#[cfg(test)]
#[path = "directory_access_tests.rs"]
mod tests;
