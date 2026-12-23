//! A chat's directory through a plugin of a real worker.
use super::*;
use dsh_cordis::js_bridge::{EvalScope, JsPluginSpec};
use dsh_core::events::EventData;
use dsh_session_working_directory::units::u030c::{AgentFacade, CancellationToken, SessionEventSnapshot, SessionFacade};

/// Does what `globalThis.__mode` names.
const PLUGIN: &str = r#"
class HarnessError extends Error { constructor(message, code) { super(message); this.code = code; } }
export function apply(ctx) {
  const heard = globalThis.__heard = [];
  ctx.on('working-directory/access', async (access, next) => {
    const mode = globalThis.__mode;
    heard.push([access.agent.id, access.path]);
    if (mode === 'refuse') throw new HarnessError('mounting', 'NOT_YET');
    if (mode === 'leave') process.exit(3);
    const directory = await next();
    if (mode === 'twice') return next();
    if (mode === 'odd') return 7;
    return mode === 'elsewhere' ? '/elsewhere' : directory;
  });
}
"#;

struct Chat(Mutex<Vec<SessionEventSnapshot>>, String);

impl SessionFacade for Chat {
    fn id(&self) -> String {
        "chat".into()
    }
    fn header_cwd(&self) -> Option<String> {
        Some(self.1.clone())
    }
    fn snapshot_events(&self) -> Vec<SessionEventSnapshot> {
        self.0.lock().unwrap().clone()
    }
    fn append(&self, event_type: &str, data: Value) -> Result<(), HarnessError> {
        let data: EventData = dsh_prelude::serde_json::from_value(data).unwrap();
        self.0.lock().unwrap().push(SessionEventSnapshot { type_: event_type.into(), data });
        Ok(())
    }
}

struct Owner(Arc<Chat>);

impl AgentFacade for Owner {
    fn session(&self) -> Arc<dyn SessionFacade> {
        self.0.clone()
    }
    fn assert_active(&self) -> Result<(), HarnessError> {
        Ok(())
    }
    fn inject_user_message(&self, _text: &str, _source_kind: &str) -> Result<(), HarnessError> {
        Ok(())
    }
}

#[tokio::test]
async fn a_plugin_takes_part_in_a_directory_access() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().canonicalize().unwrap();
    std::fs::create_dir(root.join("inner")).unwrap();
    std::fs::write(root.join("probe.mjs"), PLUGIN).unwrap();
    let (root, inner) = (root.to_string_lossy().into_owned(), root.join("inner").to_string_lossy().into_owned());

    let bridge = Arc::new(NodeJsBridge::default());
    let runtime = Runtime::new();
    let directories = own_directories();
    install_directory_access(&bridge, &runtime);
    let chat = Arc::new(Chat(Mutex::default(), root.clone()));
    let owner: Arc<dyn AgentFacade> = Arc::new(Owner(chat.clone()));

    // Without a listener the worker is not asked, nor even started.
    assert_eq!(directories.ensure(owner.clone(), None).await.unwrap(), root);

    let scope = EvalScope::new().with_cwd(home.path()).with_dsh_home(home.path());
    let spec = JsPluginSpec::new("probe", format!("{root}/probe.mjs"));
    bridge.activate_plugin(&spec, &scope).await.unwrap();
    bridge.push_event("agents/snapshot", json!([{ "id": "chat" }])).await;
    for _ in 0..100 {
        if bridge.listens_to(EVENT) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let mode = async |mode: &str| {
        bridge.eval_expression(&format!("globalThis.__mode = {mode:?}"), &scope).await.unwrap();
    };

    mode("follow").await;
    assert_eq!(directories.set(owner.clone(), "inner", None).await.unwrap(), inner);
    assert_eq!(chat.0.lock().unwrap().len(), 1);
    let heard = bridge.eval_expression("globalThis.__heard", &scope).await.unwrap().into_json();
    assert_eq!(heard, json!([["chat", "inner"]]));
    // The Host's own refusal keeps its class and code through the plugin.
    let missing = directories.set(owner.clone(), "nowhere", None).await.unwrap_err();
    assert_eq!((missing.name.as_str(), missing.code.is_empty()), ("WorkingDirectoryError", false));

    mode("refuse").await;
    let refused = directories.set(owner.clone(), root.clone(), None).await.unwrap_err();
    assert_eq!((refused.message.as_str(), refused.code.as_str()), ("mounting", "NOT_YET"));
    assert_eq!(chat.0.lock().unwrap().len(), 1, "a refused move is not recorded");

    mode("elsewhere").await;
    assert_eq!(directories.ensure(owner.clone(), None).await.unwrap(), "/elsewhere");
    mode("odd").await;
    assert!(directories.ensure(owner.clone(), None).await.is_err());
    mode("twice").await;
    let twice = directories.ensure(owner.clone(), None).await.unwrap_err();
    assert!(twice.message.contains("next() called multiple times"), "{}", twice.message);

    // A caller that gives up is not held by the plugin.
    let gone = CancellationToken::new();
    gone.abort(HarnessError::plain("enough"));
    assert!(directories.ensure(owner.clone(), Some(gone)).await.is_err());

    // A plugin that takes the worker down refuses nothing.
    mode("leave").await;
    assert_eq!(directories.ensure(owner, None).await.unwrap(), inner);
}
