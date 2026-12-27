//! Blocking question timer: observe the host, never choose an answer at zero.
use super::*;
use serde_json::json;
use std::time::Duration;

pub(super) struct Observation {
    id: String,
    visible: bool,
    holding: bool,
    until: Option<f64>,
    pub(super) focus: FocusHandle,
    _focus: Subscription,
    _stream: transport::Mux,
    timer: Option<gpui::Task<()>>,
}

fn seconds(until: f64, now: f64) -> u64 {
    ((until - now).max(0.0) / 1000.0).ceil() as u64
}

impl Observation {
    pub(super) fn seconds(&self) -> Option<u64> {
        Some(seconds(self.until?, crate::platform::now_ms()?))
    }

    pub(super) fn revealed(&mut self, visible: bool) -> bool {
        let newly_visible = visible && !self.visible;
        self.visible = visible;
        newly_visible
    }

    pub(super) fn watch(
        event: &str,
        agent: &str,
        request: &Value,
        visible: bool,
        window: &mut Window,
        cx: &mut Context<Hero>,
    ) -> Option<Self> {
        let id = request.get("timeout")?.get("id")?.as_str()?.to_owned();
        if agent.is_empty() || id.is_empty() {
            return None;
        }
        let target = (event.to_owned(), id.clone());
        let owner = cx.weak_entity();
        let items = cx.to_async();
        let receive = move |frame: Option<Value>, failed: bool| {
            let _ = owner.update(&mut items.clone(), |hero, cx| {
                let Some(row) = hero.question_mut(&target.0) else {
                    return;
                };
                let Some(timer) = row.timeout.as_mut().filter(|t| t.id == target.1) else {
                    return;
                };
                // A known deadline stays valid across a transport loss. A hold
                // can still be confirmed by its unary response in this case.
                if failed && timer.until.is_some() {
                    return;
                }
                if let Some(ms) = frame
                    .as_ref()
                    .and_then(|value| value.get("remainingMs"))
                    .and_then(Value::as_u64)
                    && let Some(now) = crate::platform::now_ms()
                {
                    timer.until = Some(now + ms as f64);
                    let event = target.0.clone();
                    timer.timer = Some(cx.spawn(async move |owner, cx| {
                        loop {
                            cx.background_executor().timer(Duration::from_secs(1)).await;
                            let more = owner.update(cx, |hero, cx| {
                                let left = hero
                                    .question_mut(&event)
                                    .and_then(|row| row.timeout.as_ref()?.seconds());
                                cx.notify();
                                left.is_some_and(|n| n > 0)
                            });
                            if !matches!(more, Ok(true)) {
                                break;
                            }
                        }
                    }));
                } else {
                    row.timeout = None;
                }
                cx.notify();
            });
        };
        let fail = receive.clone();
        let end = receive.clone();
        let stream = transport::Mux::open_finite(
            "userQuestions/watchTimeout",
            json!({"agentId":agent,"id":id}),
            move |frame| receive(Some(frame), false),
            move |_| fail(None, true),
            move || end(None, false),
        )
        .ok()?;
        let focus = cx.focus_handle();
        let event = event.to_owned();
        let on_focus = cx.on_focus_in(&focus, window, move |hero, _, cx| {
            hero.hold_question(&event, cx)
        });
        Some(Self {
            id,
            visible,
            holding: false,
            until: None,
            focus,
            _focus: on_focus,
            _stream: stream,
            timer: None,
        })
    }
}

impl Hero {
    pub(super) fn hold_question(&mut self, event: &str, cx: &mut Context<Self>) {
        let Some(row) = self.question_mut(event).filter(|row| row.busy.is_none()) else {
            return;
        };
        let Some(timer) = row.timeout.as_mut().filter(|t| !t.holding) else {
            return;
        };
        timer.holding = true;
        let event = event.to_owned();
        let id = timer.id.clone();
        let args = json!({"agentId":row.agent_id, "id":id});
        cx.spawn(async move |this, cx| {
            let held = transport::unary_result::<bool>("userQuestions/holdTimeout", args).await;
            let _ = this.update(cx, |hero, cx| {
                let Some(row) = hero.question_mut(&event) else {
                    return;
                };
                let Some(timer) = row.timeout.as_mut().filter(|t| t.id == id) else {
                    return;
                };
                if matches!(held, Ok(Some(true))) {
                    row.timeout = None;
                    cx.notify();
                } else {
                    timer.holding = false;
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn display_rounds_up_and_stops_at_zero() {
        assert_eq!(super::seconds(1001., 0.), 2);
        assert_eq!(super::seconds(1001., 1.), 1);
        assert_eq!(super::seconds(1001., 2000.), 0);
    }
}
