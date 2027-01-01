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
        if arguments["ahead"] == true {
            clock.ready();
            let (provider, application, blender) = (self.clone(), application.clone(), chat.blender);
            let used = application.clone();
            let begins = "The code runs in Blender.".to_owned();
            let content = self.go_ahead(MODEL_3D, &used, None, agent, begins, move |call| async move {
                let interrupt = Interrupt::current();
                let model = provider.modelled(&call, &application, &session, &blender, request);
                let (answer, failed_code) = tokio::select! {
                    answer = model => answer?,
                    // Dropping the request ends the code in Blender.
                    _ = interrupt.more_than(interrupt::Asked::AfterStep) => {
                        return Err(failed("The code was stopped, because the turn it began in ended. What it did before that stays.".into()));
                    }
                };
                match answer["content"].as_array().cloned() {
                    Some(content) if failed_code => Err(failed(joined(&content))),
                    content => Ok(content.unwrap_or_default()),
                }
            });
            return Ok(json!({ "content": content.await?, "application": used.name }));
        }
        let _operation = apps::Operation::begin(self, agent, self.host.root_chat(agent), application);
        clock.ready();
        Ok(self.modelled(call, application, &session, &chat.blender, request).await?.0)
    }

    /// Run `request` and describe what came of it. Whether its code failed.
    async fn modelled(
        &self,
        call: &live::Call,
        application: &Application,
        session: &str,
        blender: &tokio::sync::Mutex<Blender>,
        request: Request,
    ) -> Result<(Value, bool), HarnessError> {
        interrupt::acting();
        let work = async {
            let mut blender = blender.lock().await;
            blender.ask(request, |arguments| self.open_blender(application, session, arguments)).await.map_err(failed)
        };
        let answer = self.access.during(session, application, work).await?;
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
        let output = json!({ "content": content, "application": application.name, "structuredContent": described });
        Ok((output, answer.failed))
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
