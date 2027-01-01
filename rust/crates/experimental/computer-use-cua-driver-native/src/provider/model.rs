//! The tool that models in Blender. [`crate::modelling`] talks to it.

use std::collections::HashMap;

use super::*;
use crate::access::confirm_code;
use crate::modelling::{Blender, Request};

/// The Blenders, by chat.
#[derive(Default)]
pub(super) struct Blenders(Mutex<HashMap<String, Chat>>);

#[derive(Clone)]
struct Chat {
    blender: Arc<tokio::sync::Mutex<Blender>>,
    /// Access to Blender as it was when the person allowed code in this chat.
    /// Taking the access away ends that too.
    allowed: Option<u64>,
}

impl ComputerUse {
    /// Run the call in the chat's Blender. Access to the application is settled.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn model(
        self: &Arc<Self>,
        call: &live::Call,
        application: &Application,
        full: bool,
        arguments: &Value,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
        clock: &mut timing::Clock<'_>,
    ) -> Result<Value, HarnessError> {
        let request = Request::new(arguments)
            .map_err(|error| dsh_core_tools::units::u022b::tool_args_error(&[error]))?;
        let session = agent.id().to_string();
        let folder = self
            .helper
            .beside_home("blender")
            .ok_or_else(|| failed("DSH has no folder for Blender.".into()))?;
        let chat = self.blenders.0.lock().unwrap().entry(session.clone()).or_insert_with(|| Chat {
            blender: Arc::new(tokio::sync::Mutex::new(Blender::new(&folder, &session))),
            allowed: None,
        }).clone();
        let access = self.access.generation(&session, application)?;
        if !full && chat.allowed != Some(access) {
            let asked = self.access.during(&session, application, confirm_code(application, |question| {
                self.host.ask(agent, exec, question)
            }));
            clock.asking(asked).await?;
            if let Some(chat) = self.blenders.0.lock().unwrap().get_mut(&session) {
                chat.allowed = Some(access);
            }
        }
        call.authorize(application)?;
        let _operation = apps::Operation::begin(self, agent, self.host.root_chat(agent), application);
        clock.ready();
        interrupt::acting();
        let work = async {
            let mut blender = chat.blender.lock().await;
            blender.ask(request, |arguments| self.open_blender(application, &session, arguments)).await.map_err(failed)
        };
        let answer = self.access.during(&session, application, work).await?;
        let mut content = vec![text(&answer.text)];
        if let Some(picture) = answer.picture {
            content.push(self.save_jpeg(picture).await?);
        }
        let mut described = json!({ "pid": answer.pid });
        if let Some(pid) = answer.pid {
            // For Live View, which shows the window the chat works in.
            let windows = self.windows(pid, &json!({ "session": session })).await.unwrap_or_default();
            call.uses(pid, windows.clone());
            if let Some(window) = windows.first().filter(|window| window.on_screen) {
                call.show(application, pid, window.id, false);
            }
            described = windows::described(application, Some(pid), &windows);
        }
        Ok(json!({ "content": content, "application": application.name, "structuredContent": described }))
    }

    /// Open another Blender behind the person's windows. Its process ID.
    async fn open_blender(
        &self,
        application: &Application,
        session: &str,
        arguments: Vec<String>,
    ) -> Result<Option<i64>, String> {
        let request = json!({
            "session": session,
            "name": opened_by(application),
            "creates_new_application_instance": true,
            "additional_arguments": arguments,
        });
        let answer = self.driver("launch_app", &request).await.map_err(|error| error.message)?;
        if answer["isError"] == true {
            let said = answer["content"][0]["text"].as_str().unwrap_or("Blender did not open.");
            return Err(said.to_owned());
        }
        Ok(answer["structuredContent"]["pid"].as_i64())
    }
}
