//! The started-session picker is independent of the draft for a new task.
//! Its callbacks are scoped to one mount, including across A → B → A switches.
use std::{cell::RefCell, collections::HashSet, rc::Rc};

use dsh_client_ui_agent_preset::{
    browser_model::{
        AGENT_PRESETS_LIST_ENDPOINT, AGENT_PRESETS_SELECT_ENDPOINT, BrowserAgentPresetRoster,
        MAX_AGENT_PRESETS,
    },
    units::u154a::{
        Action, AgentPresetCopy, AgentPresetOption, AgentPresetSeatState, AgentPresetSeatView,
        SeatActions, SeatError, preset_display_text, seat_options, seat_ready,
    },
};
use dsh_ui_prelude::locale::Catalog;
use gpui::{App, Context, Entity, Task, Window, prelude::*};
use serde_json::{Value, json};

use super::{Hero, chat::ProjectionValues};
use crate::transport;

const DISMISSED: &str = "dsh.agent-preset.composer-notice-dismissed";

#[derive(Default)]
pub(super) struct ComposerPreset {
    active: RefCell<Option<Active>>,
    notice: Notice,
}

#[derive(Default)]
struct Notice {
    dismissed: Option<bool>,
    yielded: HashSet<String>,
}

impl Notice {
    fn visible(&self, session: &str, state: &AgentPresetSeatState) -> bool {
        let has = |id: &str| state.options.iter().any(|row| row.id == id);
        self.dismissed == Some(false)
            && !self.yielded.contains(session)
            && seat_ready(state)
            && has("standard")
            && has("chat")
    }

    fn load(&mut self, read: impl FnOnce(&str) -> Option<String>) {
        self.dismissed
            .get_or_insert_with(|| read(DISMISSED).as_deref() == Some("true"));
    }

    fn dismiss(&mut self, write: impl FnOnce(&str, &str)) {
        self.dismissed = Some(true);
        write(DISMISSED, "true");
    }

    fn yield_to_editor(&mut self, active: &Active) {
        if self.visible(&active.session, &active.state) {
            self.yielded.insert(active.session.clone());
        }
    }
}

struct Active {
    session: String,
    mount: Rc<()>,
    state: AgentPresetSeatState,
    view: Option<Entity<AgentPresetSeatView>>,
    load: Option<Task<()>>,
    recorded: Option<String>,
}

// Check both fields from the *same* projection. A summary can turn nonblank
// when a prompt is accepted, before the first turn actually starts.
fn offered(main: bool, values: &ProjectionValues) -> bool {
    main && values.agent_preset_selectable == Some(true)
        && values
            .session_list_metadata
            .as_ref()
            .and_then(|m| m.get("blank"))
            .and_then(Value::as_bool)
            == Some(false)
}

impl Active {
    fn record(&mut self, id: Option<String>) {
        if self.recorded != id {
            self.recorded = id.clone();
            self.state.current = id.unwrap_or_default();
        }
    }

    fn begin(&mut self, id: &str, developer_tools: bool) -> Option<AgentPresetOption> {
        if self.state.busy || self.state.current == id {
            return None;
        }
        let row = seat_options(&self.state, developer_tools)
            .into_iter()
            .find(|row| row.id == id)?;
        self.state.busy = true;
        self.state.error = None;
        Some(row)
    }

    fn settle(&mut self, result: Result<String, String>) -> Option<String> {
        self.state.busy = false;
        match result {
            Ok(effective) => {
                self.state.current = effective;
                None
            }
            Err(reason) => {
                self.state.error = Some(SeatError::Message(reason.clone()));
                Some(reason)
            }
        }
    }
}

fn save_dismissal(name: &str, value: &str) {
    if let Some(storage) = crate::platform::local_storage() {
        let _ = storage.set_item(name, value);
    }
}

fn select_args(session: &str, id: &str) -> Value {
    json!({"agentId": session, "agentPreset": id})
}

fn refusal(error: transport::UnaryFailure) -> String {
    match error {
        transport::UnaryFailure::Transport(message) => message,
        transport::UnaryFailure::Remote(error) => error
            .pointer("/details/reason")
            .and_then(Value::as_str)
            .or_else(|| error["message"].as_str())
            .unwrap_or_default()
            .to_owned(),
    }
}

/// The preset texts in the interface language.
pub(super) fn copy(cx: &App) -> AgentPresetCopy {
    AgentPresetCopy::new(cx.global::<Catalog>().locale())
}

#[cfg(test)]
thread_local! {
    static ROSTER_FIXTURE: RefCell<std::collections::VecDeque<Option<BrowserAgentPresetRoster>>> =
        RefCell::default();
}

#[cfg(test)]
pub(super) fn fixture_roster() {
    let roster = serde_json::from_value(json!({"presets": [{"id": "standard"}, {"id": "chat"}]})).unwrap();
    ROSTER_FIXTURE.with_borrow_mut(|replies| *replies = [Some(roster)].into());
}

async fn read_roster() -> Option<BrowserAgentPresetRoster> {
    #[cfg(test)]
    if let Some(result) = ROSTER_FIXTURE.with_borrow_mut(|replies| replies.pop_front()) {
        return result;
    }
    transport::unary::<BrowserAgentPresetRoster>(AGENT_PRESETS_LIST_ENDPOINT, json!({}))
        .await.ok().filter(|roster| roster.presets.len() <= MAX_AGENT_PRESETS)
}

impl Hero {
    pub(super) fn offers_composer_preset(&self) -> bool {
        // Hero owns the main editor. Never consult stand-in figures while switching.
        offered(self.turn.session.is_some(), &self.turn.projections.borrow())
    }

    fn owns_picker(&self, mount: &Rc<()>) -> bool {
        self.offers_composer_preset()
            && self
                .composer_preset
                .active
                .borrow()
                .as_ref()
                .is_some_and(|a| {
                    Rc::ptr_eq(mount, &a.mount) && self.turn.session.as_ref() == Some(&a.session)
                })
    }

    pub(super) fn yield_composer_preset(&mut self) {
        let p = &mut self.composer_preset;
        if let Some(active) = p.active.get_mut()
            && self.turn.session.as_ref() == Some(&active.session)
        {
            p.notice.yield_to_editor(active);
        }
    }

    pub(super) fn composer_preset_seat(
        &self,
        width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<AgentPresetSeatView>> {
        let mut slot = self.composer_preset.active.borrow_mut();
        if !self.offers_composer_preset() {
            *slot = None;
            return None;
        }
        let session = self.turn.session.as_ref()?;
        let recorded = self.turn.projections.borrow().agent_preset.clone();
        if !slot.as_ref().is_some_and(|a| &a.session == session) {
            let mount = Rc::new(());
            *slot = Some(Active {
                session: session.clone(),
                mount: mount.clone(),
                recorded,
                state: Default::default(),
                view: None,
                load: None,
            });
            cx.defer_in(window, move |hero, window, cx| {
                hero.load_composer_preset(mount, window, cx)
            });
            return None;
        }
        let active = slot.as_mut()?;
        active.record(recorded);
        let view = active.view.clone()?;
        if !seat_ready(&active.state) {
            return None;
        }
        let notice = self
            .composer_preset
            .notice
            .visible(session, &active.state)
            .then(|| {
                let action = |close: bool| -> Action {
                    let hero = cx.weak_entity();
                    let mount = active.mount.clone();
                    Rc::new(move |window, cx| {
                        let _ = hero.update(cx, |hero, cx| {
                            if !hero.owns_picker(&mount) {
                                return;
                            }
                            if close {
                                hero.composer_preset.notice.dismiss(save_dismissal);
                            } else {
                                hero.yield_composer_preset();
                                hero.focus_composer(window, cx);
                            }
                            hero.sync_composer(window, cx);
                        });
                    })
                };
                (action(true), action(false))
            });
        view.update(cx, |view, cx| {
            view.set_composer(
                copy(cx),
                &active.state,
                self.settings.general.developer_tools,
                width,
                notice,
                cx,
            )
        });
        Some(view)
    }

    fn load_composer_preset(&mut self, mount: Rc<()>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.owns_picker(&mount) {
            return;
        }
        self.composer_preset.notice.load(|name| {
            crate::platform::local_storage()?
                .get_item(name)
                .ok()
                .flatten()
        });
        let session = self.turn.session.clone().unwrap();
        let needs_composed = self.turn.projections.borrow().agent_preset.is_none();
        let active = self.composer_preset.active.get_mut().as_mut().unwrap();
        active.state.error = None;
        active.load = Some(cx.spawn_in(window, async move |hero, cx| {
            let roster = read_roster().await;
            let composed = if roster.is_some() && needs_composed {
                transport::unary_optional::<String>(
                    "agentPresets/composed",
                    json!({"agentId": session}),
                )
                .await
                .ok()
                .flatten()
            } else {
                None
            };
            let _ = hero.update_in(cx, |hero, window, cx| {
                hero.take_composer_preset(mount, roster, composed, window, cx);
            });
        }));
    }

    pub(super) fn retry_composer_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mount = self.composer_preset.active.get_mut().as_ref()
            .filter(|active| active.view.is_none()).map(|active| active.mount.clone());
        if let Some(mount) = mount {
            self.load_composer_preset(mount, window, cx);
        }
    }

    fn take_composer_preset(
        &mut self,
        mount: Rc<()>,
        roster: Option<BrowserAgentPresetRoster>,
        composed: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.owns_picker(&mount) {
            return;
        }
        let active = self.composer_preset.active.get_mut().as_mut().unwrap();
        active.load = None;
        let Some(roster) = roster else {
            let text = copy(cx).t("brokenBadge");
            active.state.error = Some(SeatError::Message(text.to_string()));
            self.show_held_warning_toast(text, true, 8000, window, cx);
            return;
        };
        let owner = cx.weak_entity();
        let actions = SeatActions {
            load: Rc::new(|_, _| {}),
            introduced: Rc::new(|_, _| {}),
            dismiss_refusal: Rc::new(|_, _, _| {}),
            select: Rc::new(move |id, window, cx| {
                let owner = owner.clone();
                let mount = mount.clone();
                let id = id.to_owned();
                window.defer(cx, move |window, cx| {
                    let _ = owner.update(cx, |hero, cx| hero.pick_composer_preset(mount, id, window, cx));
                });
            }),
        };
        active.state.options = roster.presets.into_iter()
            .filter(|row| !row.id.is_empty() && row.broken.is_none())
            .map(|row| AgentPresetOption { id: row.id, name: row.name, description: row.description })
            .collect();
        active.state.current = active.recorded.clone().or(composed).unwrap_or_default();
        active.view = Some(cx.new(|cx| AgentPresetSeatView::new(copy(cx), actions, window, cx)));
        self.sync_composer(window, cx);
    }

    fn pick_composer_preset(
        &mut self,
        mount: Rc<()>,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.owns_picker(&mount) {
            return;
        }
        self.composer_preset.notice.dismiss(save_dismissal);
        let active = self.composer_preset.active.get_mut().as_mut().unwrap();
        let Some(row) = active.begin(&id, self.settings.general.developer_tools) else {
            self.sync_composer(window, cx);
            return;
        };
        let args = select_args(&active.session, &id);
        self.sync_composer(window, cx);
        cx.spawn_in(window, async move |hero, cx| {
            let result = transport::unary_result::<String>(AGENT_PRESETS_SELECT_ENDPOINT, args)
                .await
                .map_err(refusal)
                .and_then(|value| value.ok_or_else(|| id.clone()));
            let _ = hero.update_in(cx, |hero, window, cx| {
                if !hero.owns_picker(&mount) {
                    return;
                }
                let active = hero.composer_preset.active.get_mut().as_mut().unwrap();
                if let Some(reason) = active.settle(result) {
                    let copy = copy(cx);
                    let name = preset_display_text(
                        &row.id,
                        row.name.as_deref(),
                        row.description.as_deref(),
                        &copy,
                    )
                    .name;
                    let text =
                        copy.t_with("switchRefused", &[("name", &name), ("reason", &reason)]);
                    hero.show_held_warning_toast(text, true, 8000, window, cx);
                } else {
                    hero.refresh_projections(window, cx);
                }
                hero.sync_composer(window, cx);
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn a_failed_composer_roster_load_settles_on_its_mount(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let roster = serde_json::from_value(json!({"presets": [{"id": "standard"}, {"id": "chat"}]})).unwrap();
        ROSTER_FIXTURE.with_borrow_mut(|replies| *replies = [None, Some(roster)].into());
        let (chat, cx) = cx.add_window_view(Hero::new);
        let mount = chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some("imported".into());
            *chat.turn.projections.borrow_mut() = serde_json::from_value(json!({
                "sessionListMetadata": {"blank": false}, "agentPresetSelectable": true, "agentPreset": "standard"
            })).unwrap();
            assert!(chat.composer_preset_seat(500.0, window, cx).is_none());
            chat.composer_preset.active.borrow().as_ref().unwrap().mount.clone()
        });
        cx.run_until_parked();
        chat.update_in(cx, |chat, window, cx| {
            let active = chat.composer_preset.active.get_mut().as_ref().unwrap();
            assert!(Rc::ptr_eq(&active.mount, &mount));
            assert!(active.state.error.is_some(), "the mounted picker must record a failed load");
            assert!(active.load.is_none());

            chat.mux_lost(window, cx);
            chat.mux_ready(window, cx);
            let active = chat.composer_preset.active.get_mut().as_ref().unwrap();
            assert!(Rc::ptr_eq(&active.mount, &mount));
            assert!(active.load.is_some() && active.state.error.is_none(), "recovery retries the same mount");
        });
        cx.run_until_parked();
        chat.update_in(cx, |chat, window, cx| {
            assert!(chat.composer_preset_seat(500.0, window, cx).is_some());
        });
    }

    fn active() -> Active {
        Active {
            session: "imported".into(),
            mount: Rc::new(()),
            view: None,
            load: None,
            recorded: None,
            state: AgentPresetSeatState {
                current: "standard".into(),
                options: ["standard", "chat", "minimal"]
                    .into_iter()
                    .map(|id| AgentPresetOption {
                        id: id.into(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
        }
    }

    #[test]
    fn requires_main_and_both_live_projection_values() {
        let values = |value| serde_json::from_value::<ProjectionValues>(value).unwrap();
        let imported =
            values(json!({"sessionListMetadata":{"blank":false},"agentPresetSelectable":true}));
        assert!(offered(true, &imported));
        assert!(!offered(false, &imported));
        for row in [
            json!({"blank":false,"agentPresetSelectable":true}),
            json!({"sessionListMetadata":{"blank":true},"agentPresetSelectable":true}),
            json!({"sessionListMetadata":{"blank":false}}),
            json!({"sessionListMetadata":{"blank":false},"agentPresetSelectable":false}),
            json!({"sessionListMetadata":{"blank":null},"agentPresetSelectable":true}),
        ] {
            assert!(!offered(true, &values(row)));
        }
    }

    #[test]
    fn notice_yields_only_for_presented_pair_and_dismissal_survives_reload() {
        let mut storage = std::collections::HashMap::<String, String>::new();
        let mut notice = Notice::default();
        notice.load(|name| storage.get(name).cloned());
        let mut seat = active();
        let options = std::mem::take(&mut seat.state.options);
        notice.yield_to_editor(&seat);
        seat.state.options = options;
        assert!(notice.visible(&seat.session, &seat.state));
        notice.yield_to_editor(&seat);
        assert!(!notice.visible(&seat.session, &seat.state));
        assert!(notice.visible("other", &seat.state));
        let mut reload = Notice::default();
        reload.load(|name| storage.get(name).cloned());
        assert!(reload.visible(&seat.session, &seat.state));
        reload.dismiss(|name, value| {
            storage.insert(name.into(), value.into());
        });
        assert_eq!(
            storage["dsh.agent-preset.composer-notice-dismissed"],
            "true"
        );
        let mut next = Notice::default();
        next.load(|name| storage.get(name).cloned());
        assert!(!next.visible("other", &seat.state));
        seat.state.options.retain(|row| row.id != "chat");
        assert!(!notice.visible("other", &seat.state));
    }

    #[test]
    fn selection_is_single_flight_and_follows_only_effective_choice() {
        let mut seat = active();
        assert!(seat.begin("standard", false).is_none());
        assert!(seat.begin("minimal", false).is_none());
        assert!(seat.begin("chat", false).is_some());
        assert!(seat.begin("chat", false).is_none());
        assert_eq!(
            select_args(&seat.session, "chat"),
            json!({"agentId":"imported","agentPreset":"chat"})
        );
        let reason = refusal(transport::UnaryFailure::Remote(
            json!({"message":"outer","details":{"reason":"fixed"}}),
        ));
        assert_eq!(seat.settle(Err(reason)).as_deref(), Some("fixed"));
        assert_eq!(seat.state.current, "standard");
        assert!(seat.begin("chat", false).is_some());
        assert!(seat.state.error.is_none());
        assert!(seat.settle(Ok("chat".into())).is_none());
        seat.record(None);
        assert_eq!(seat.state.current, "chat");
        seat.record(Some("standard".into()));
        assert_eq!(seat.state.current, "standard");
    }
}
