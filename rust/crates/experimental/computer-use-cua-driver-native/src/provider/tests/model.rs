//! The tool that models in Blender.
use super::session_apps::{act, begin_turn};
use super::*;
use crate::modelling::tests::{Folder, stand_in};

/// Allows every application, and answers the question about code with `code`.
struct Person {
    code: &'static str,
    asked: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl Host for Person {
    async fn ask(&self, _: &Arc<Agent>, _: &ToolRunContext, question: Value) -> Result<Value, AskFailure> {
        let id = question["questions"][0]["id"].as_str().unwrap().to_owned();
        let answer = if id == "cua-app-access" { "Allow for this session" } else { self.code };
        self.asked.lock().unwrap().push(id.clone());
        Ok(json!({ "answers": [{ "id": id, "selected": [answer] }] }))
    }

    fn attachments(&self) -> Arc<dyn AttachmentStore> {
        panic!("unexpected image persisted")
    }
}

pub(super) type Seen = Arc<Mutex<Vec<String>>>;

pub(super) fn blender(folder: &Folder, code: &'static str) -> (Arc<ComputerUse>, Seen, Seen) {
    let (asked, launched) = (Seen::default(), Seen::default());
    let mut helper = Helper::new(PathBuf::new(), folder.0.join("driver"));
    let starts = launched.clone();
    helper.respond = Some(Box::new(move |call| {
        if call["method"] == "application" {
            return Ok(json!({ "name": "Blender", "bundleId": "org.blenderfoundation.blender", "path": "/Applications/Blender.app" }));
        }
        let arguments = &call["arguments"];
        let mut answer = json!({ "content": [{ "type": "text", "text": "done" }] });
        if call["tool"] == "launch_app" {
            assert_eq!(arguments["creates_new_application_instance"], true);
            let list = arguments["additional_arguments"].as_array().unwrap();
            let list: Vec<_> = list.iter().map(|one| one.as_str().unwrap().to_owned()).collect();
            answer["structuredContent"] = json!({ "pid": stand_in(&list) });
            starts.lock().unwrap().push(list.join(" "));
        }
        Ok(answer)
    }));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = ComputerUse::new(helper, access, Arc::new(Person { code, asked: asked.clone() }));
    provider.permitted.store(true, Ordering::Relaxed);
    (Arc::new(provider), asked, launched)
}

#[tokio::test]
async fn code_in_blender_is_asked_for_once_in_a_chat() {
    let _live = LIVE.lock().await;
    let folder = Folder::new();
    let (provider, asked, launched) = blender(&folder, "Allow for this chat");
    let agent = live_session("test-blender");
    begin_turn(&agent, 1);
    for code in ["print(1)", "print(2)"] {
        let arguments = json!({ "title": "Cup", "code": code, "views": [] });
        let result = act(&provider, &agent, MODEL_3D, arguments).await;
        assert!(!result.is_error, "{:?}", result.content);
        let value = result.value.unwrap();
        assert!(value["content"][0]["text"].as_str().unwrap().contains(code), "{value}");
        assert_eq!(value["application"], "Blender");
    }
    assert_eq!(*asked.lock().unwrap(), ["cua-app-access", "cua-blender-code"]);
    assert_eq!(launched.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn blender_stays_closed_when_the_person_refuses_code() {
    let _live = LIVE.lock().await;
    let folder = Folder::new();
    let (provider, _, launched) = blender(&folder, "Deny");
    let agent = live_session("test-blender-refused");
    begin_turn(&agent, 1);
    let result = act(&provider, &agent, MODEL_3D, json!({ "title": "Cup", "code": "print(1)" })).await;
    assert!(result.is_error && format!("{:?}", result.content).contains("not approved"), "{:?}", result.content);
    assert!(launched.lock().unwrap().is_empty());
}
