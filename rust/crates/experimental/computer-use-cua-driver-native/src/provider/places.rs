//! Parts of the screen that are no application's window: the desktop with its
//! icons, the Dock, and the whole screen as a picture.

use std::collections::HashSet;

use super::*;
use crate::access::confirm_screen;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spot {
    Desktop,
    Dock,
    /// Only a picture: nothing can be pressed in it.
    Screen,
}

impl Spot {
    /// What `app` means when it is none of an application. A process or a
    /// window that is named as well says more.
    pub(super) fn named(tool: &Tool, arguments: &Value) -> Option<Self> {
        if tool.target != Target::Window || !arguments["pid"].is_null() || !arguments["window_id"].is_null() {
            return None;
        }
        match arguments["app"].as_str()?.trim().to_lowercase().as_str() {
            "desktop" => Some(Self::Desktop),
            "dock" | "com.apple.dock" => Some(Self::Dock),
            "screen" | "whole screen" | "entire screen" => Some(Self::Screen),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Places {
    /// The windows of the desktop and the Dock that were read.
    windows: Mutex<HashSet<i64>>,
    /// The chats that may see the whole screen.
    seen: Mutex<HashSet<String>>,
}

impl Places {
    /// Window `id` is the desktop or the Dock. Neither is shown in pictures or
    /// in Live View: their rows say all there is.
    pub(super) fn holds(&self, id: i64) -> bool {
        self.windows.lock().unwrap().contains(&id)
    }
}

impl ComputerUse {
    /// Point `arguments` at the window of `spot`, which belongs to `application`.
    pub(super) async fn at(&self, spot: Spot, application: &Application, arguments: &mut Value) -> Result<(), HarnessError> {
        let kind = if spot == Spot::Dock { windows::DOCK } else { windows::DESKTOP };
        let none = || failed(format!("The {kind} is not shown on this Mac now."));
        let pid = application.pid.ok_or_else(none)?;
        let listed = self.driver("list_windows", &json!({ "session": arguments["session"], "pid": pid })).await?;
        let windows = listed["structuredContent"]["windows"].as_array();
        let window = windows
            .into_iter()
            .flatten()
            .filter(|window| window["kind"] == kind)
            // With several displays, the desktop that has the icons is the one
            // at the origin of the screen.
            .min_by_key(|window| ["x", "y"].map(|side| window["bounds"][side].as_f64().unwrap_or_default().abs() as i64))
            .and_then(|window| window["window_id"].as_i64())
            .ok_or_else(none)?;
        self.places.windows.lock().unwrap().insert(window);
        arguments["pid"] = json!(pid);
        arguments["window_id"] = json!(window);
        Ok(())
    }

    /// Every display as the person sees it, without DSH and without the
    /// applications set to Always deny.
    pub(super) async fn whole_screen(
        &self,
        tool: &Tool,
        session: &str,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
        clock: &mut timing::Clock<'_>,
    ) -> Result<Value, HarnessError> {
        if tool.name != "get_window_state" {
            return Err(dsh_core_tools::units::u022b::tool_args_error(&[
                "Screen is only a picture, read with get_window_state: act in an application's window".into(),
            ]));
        }
        self.check_permissions().await?;
        if self.blind.load(Ordering::Relaxed) {
            return Err(failed("A picture of the screen needs Screen Recording access in Plugins > Computer use.".into()));
        }
        if !live::full_control(session) && !self.places.seen.lock().unwrap().contains(session) {
            clock.asking(confirm_screen(|question| self.host.ask(agent, exec, question))).await?;
            self.places.seen.lock().unwrap().insert(session.to_owned());
        }
        clock.ready();
        let (without, refused) = self.unseen(session).await?;
        let answer = self
            .helper
            .request(json!({ "method": "displays", "without": without }))
            .await
            .map_err(failed)?;
        let displays = answer["displays"].as_array().filter(|displays| !displays.is_empty());
        let displays = displays.ok_or_else(|| failed("macOS returned no picture of the screen.".into()))?;
        let mut content = vec![text(if refused {
            "The screen, without DSH and without the applications this chat may not use. Only to look: to act, read the application's window by its name."
        } else {
            "The screen, without DSH. Only to look: to act, read the application's window by its name."
        })];
        for (number, display) in displays.iter().enumerate() {
            let side = |index: usize| display["bounds"][index].as_f64().unwrap_or_default().round() as i64;
            if displays.len() > 1 {
                let main = if display["main"] == true { ", the main one" } else { "" };
                content.push(text(&format!(
                    "Display {}{main}: {} by {} points, from ({}, {}).", number + 1, side(2), side(3), side(0), side(1)
                )));
            }
            let block = json!({ "type": "image", "mimeType": "image/png", "data": display["data"] });
            content.push(self.keep(&block, None, false).await?.0);
        }
        let (mut windows, _) = self.windows_in_use(session, &json!({ "on_screen_only": true }), None).await?;
        content.append(&mut windows);
        Ok(json!({ "content": content }))
    }

    /// The processes with a window on the screen that a picture of it leaves
    /// out, and whether one of them is set to Always deny.
    async fn unseen(&self, session: &str) -> Result<(Vec<i64>, bool), HarnessError> {
        let listed = self.driver("list_windows", &json!({ "session": session, "on_screen_only": true })).await?;
        let windows = listed["structuredContent"]["windows"].as_array();
        let windows = windows.ok_or_else(|| failed("The windows could not be listed.".into()))?;
        let mut pids: Vec<i64> = windows.iter().filter_map(|window| window["pid"].as_i64()).collect();
        pids.sort_unstable();
        pids.dedup();
        let (mut without, mut refused) = (Vec::new(), false);
        for pid in pids {
            let known = self.helper.request(json!({ "method": "application", "pid": pid })).await;
            let hidden = match known.map(|known| Application::from_helper(&known)) {
                Ok(application) if refuse_itself(&application).is_err() => true,
                Ok(application) => {
                    let denied = self.access.denied(session, &application);
                    refused |= denied;
                    denied
                }
                // What cannot be told from a refused application stays out.
                Err(_) => true,
            };
            if hidden {
                without.push(pid);
            }
        }
        Ok((without, refused))
    }
}
