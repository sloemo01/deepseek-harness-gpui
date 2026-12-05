//! Settings › Agent presets through the shared `AgentPresetSectionView`, fed
//! by the Host roster (`agentPresets/list`), preset documents
//! (`agentPresets/read`) and the registry default setting.

use std::rc::Rc;

use dsh_client_ui_agent_preset::browser_model::{
    AGENT_PRESET_SETTINGS_NS, AGENT_PRESETS_READ_ENDPOINT, BrowserAgentPresetDocument,
};
use dsh_client_ui_agent_preset::units::u154a::model::{
    AgentPresetRow, AgentPresetSectionState, PresetView, RosterStatus,
};
use dsh_client_ui_agent_preset::units::u154a::{
    AgentPresetCopy, AgentPresetSectionView, SectionActions,
};
use dsh_ui_prelude::{Locale, Localize};
use gpui::{AnyElement, App, Context, Entity, IntoElement, Window, prelude::*};
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

#[derive(Default)]
pub(super) struct PresetsSection {
    view: Option<Entity<AgentPresetSectionView>>,
    pub(super) state: AgentPresetSectionState,
}

impl PresetsSection {
    /// Adopt the roster `agentPresets/list` returned, keeping broken rows.
    pub(super) fn set_rows(&mut self, rows: Vec<AgentPresetRow>) {
        self.state.rows = rows;
        self.state.status = RosterStatus::Ready;
        self.state.error = None;
    }
}

fn hero_action(
    hero: gpui::WeakEntity<Hero>,
    run: impl Fn(&mut Hero, &mut Window, &mut Context<Hero>) + 'static,
) -> Rc<dyn Fn(&mut Window, &mut App)> {
    let run = Rc::new(run);
    // Section actions can fire while Hero is rendering (the view's
    // constructor loads), so they run on the next effect cycle.
    Rc::new(move |window, cx| {
        let run = run.clone();
        let hero = hero.clone();
        window.defer(cx, move |window, cx| {
            let _ = hero.update(cx, |hero, cx| run(hero, window, cx));
        });
    })
}

impl Hero {
    fn open_preset_view(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::unary::<BrowserAgentPresetDocument>(
                AGENT_PRESETS_READ_ENDPOINT,
                json!({ "agentPreset": id }),
            )
            .await;
            let _ = this.update(cx, |hero, cx| {
                match result {
                    Ok(document) => {
                        hero.presets_section.state.view = Some(PresetView {
                            title: document
                                .name
                                .clone()
                                .unwrap_or_else(|| document.agent_preset.clone()),
                            id: document.agent_preset,
                            content: document.content,
                        });
                    }
                    Err(error) => hero.presets_section.state.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn make_default_preset(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.presets_section.state.saving = true;
        cx.notify();
        let revision = self.settings_revision(AGENT_PRESET_SETTINGS_NS);
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::unary::<Value>(
                "settings/mutate",
                json!({
                    "ns": AGENT_PRESET_SETTINGS_NS,
                    "ops": [{"op": "set", "path": ["default"], "value": id}],
                    "expectedRevision": revision,
                }),
            )
            .await;
            let _ = this.update_in(cx, |hero, window, cx| {
                hero.presets_section.state.saving = false;
                if let Err(error) = result {
                    hero.presets_section.state.error = Some(error);
                }
                hero.load_settings(window, cx);
                hero.load_presets(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The shared Agent presets section, created on first open.
    pub(super) fn presets_section_view(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let developer_tools = self.settings.general.developer_tools;
        let state = self.presets_section.state.clone();
        let view = match &self.presets_section.view {
            Some(view) => view.clone(),
            None => {
                let hero = cx.weak_entity();
                let actions = SectionActions {
                    load: hero_action(hero.clone(), |hero, window, cx| {
                        hero.load_presets(window, cx)
                    }),
                    view: {
                        let hero = hero.clone();
                        Rc::new(move |id: &str, window: &mut Window, cx: &mut App| {
                            let id = id.to_owned();
                            let hero = hero.clone();
                            window.defer(cx, move |window, cx| {
                                let _ = hero
                                    .update(cx, |hero, cx| hero.open_preset_view(id, window, cx));
                            });
                        })
                    },
                    close_view: hero_action(hero.clone(), |hero, _, cx| {
                        hero.presets_section.state.view = None;
                        cx.notify();
                    }),
                    make_default: {
                        let hero = hero.clone();
                        Rc::new(move |id: &str, window: &mut Window, cx: &mut App| {
                            let id = id.to_owned();
                            let hero = hero.clone();
                            window.defer(cx, move |window, cx| {
                                let _ = hero.update(cx, |hero, cx| {
                                    hero.make_default_preset(id, window, cx)
                                });
                            });
                        })
                    },
                    start_creator_draft: Some(hero_action(
                        hero.clone(),
                        |hero, window, cx| {
                            hero.close_settings_from(window, cx);
                            // As the oracle's `stage('cordis', true)`, the
                            // Creator chip introduces itself once.
                            hero.presets.introduce = true;
                            let prompt = cx.t("entryCustomization", "native.createPrompt.preset");
                            hero.start_session_with_prompt(&prompt, Some("cordis"), window, cx);
                        },
                    )),
                    close_settings: hero_action(hero, |hero, window, cx| {
                        hero.close_settings_from(window, cx)
                    }),
                };
                let view = cx.new(|cx| {
                    AgentPresetSectionView::new(
                        AgentPresetCopy::new(Locale::En),
                        actions,
                        window,
                        cx,
                    )
                });
                self.presets_section.view = Some(view.clone());
                view
            }
        };
        view.update(cx, |view, cx| {
            view.update(state, developer_tools, window, cx)
        });
        view.into_any_element()
    }
}
