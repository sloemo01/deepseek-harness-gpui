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
    /// Oracle `viewRequest`: the read generation that still owns the viewer.
    view_request: u64,
}

impl PresetsSection {
    /// Adopt the roster `agentPresets/list` returned, keeping broken rows.
    pub(super) fn set_rows(&mut self, rows: Vec<AgentPresetRow>) {
        self.state.rows = rows;
        self.state.status = RosterStatus::Ready;
        self.state.error = None;
    }
}

/// The viewer's document (`PresetView`): the published name, else the id.
fn preset_view(document: BrowserAgentPresetDocument) -> PresetView {
    PresetView {
        title: document
            .name
            .unwrap_or_else(|| document.agent_preset.clone()),
        id: document.agent_preset,
        content: document.content,
    }
}

/// `writeDefaultPreset`: the registry's volatile `selectedDefault`, never its
/// composed `default`, and unfenced as the oracle's user-initiated save is.
fn default_preset_args(id: &str) -> Value {
    json!({
        "ns": AGENT_PRESET_SETTINGS_NS,
        "ops": [{"op": "set", "path": ["selectedDefault"], "value": id}],
    })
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
        // Oracle `view()`: every read starts from a clean slate, and one a close
        // or a newer read superseded never lands.
        self.presets_section.view_request += 1;
        let request = self.presets_section.view_request;
        self.presets_section.state.error = None;
        self.presets_section.state.view = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::unary::<BrowserAgentPresetDocument>(
                AGENT_PRESETS_READ_ENDPOINT,
                json!({ "agentPreset": id }),
            )
            .await;
            let _ = this.update(cx, |hero, cx| {
                if hero.presets_section.view_request != request {
                    return;
                }
                match result {
                    Ok(document) => {
                        hero.presets_section.state.view = Some(preset_view(document));
                    }
                    Err(error) => hero.presets_section.state.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn make_default_preset(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        // Oracle `save()`: one save at a time, and it starts without a stale error.
        if self.presets_section.state.saving {
            return;
        }
        self.presets_section.state.saving = true;
        self.presets_section.state.error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result =
                transport::unary::<Value>("settings/mutate", default_preset_args(&id)).await;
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
        let locale = cx.global::<dsh_ui_prelude::Catalog>().locale();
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
                        // Oracle `closeView()`: a read still in flight is retired.
                        hero.presets_section.view_request += 1;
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
                        AgentPresetCopy::new(locale),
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
            view.set_copy(AgentPresetCopy::new(locale));
            view.update(state, developer_tools, window, cx)
        });
        view.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_client_ui_agent_preset::units::u154a::model::{section_groups, selection_action};

    fn copy() -> AgentPresetCopy {
        AgentPresetCopy::new(Locale::En)
    }

    fn row(id: &str, name: Option<&str>, is_default: bool, broken: Option<&str>) -> AgentPresetRow {
        AgentPresetRow {
            id: id.into(),
            is_default,
            name: name.map(str::to_owned),
            description: None,
            broken: broken.map(str::to_owned),
        }
    }

    /// The roster the Host answers with, in its own order: shipped presets
    /// first, then the user's own, with one that failed to load last.
    fn roster() -> Vec<AgentPresetRow> {
        vec![
            row("standard", None, true, None),
            row("ptc", None, false, None),
            row("cordis", None, false, None),
            row("mine", Some("Mine"), false, None),
            row("broken", Some("Broken"), false, Some("cannot resolve row")),
        ]
    }

    fn section() -> PresetsSection {
        let mut section = PresetsSection::default();
        section.set_rows(roster());
        section
    }

    fn ids(rows: &[AgentPresetRow]) -> Vec<&str> {
        rows.iter().map(|row| row.id.as_str()).collect()
    }

    /// The pill `AgentPresetSectionView::card` draws for a row of one group.
    fn pill(row: &AgentPresetRow, built_in: bool) -> String {
        let key = if row.is_default {
            "inUse"
        } else if built_in {
            "builtInGroup"
        } else {
            "customGroup"
        };
        copy().t(key).to_string()
    }

    #[test]
    fn roster_rows_keep_host_order_and_broken_rows() {
        let mut section = PresetsSection::default();
        section.state.error = Some("stale failure".into());
        section.set_rows(roster());
        assert_eq!(section.state.status, RosterStatus::Ready);
        assert_eq!(section.state.error, None);
        assert_eq!(
            ids(&section.state.rows),
            ["standard", "ptc", "cordis", "mine", "broken"]
        );
        assert_eq!(
            section.state.rows[4].broken.as_deref(),
            Some("cannot resolve row")
        );
    }

    #[test]
    fn built_in_cards_precede_custom_cards_in_roster_order() {
        let state = section().state;
        let groups = section_groups(&state, true, false);
        assert_eq!(groups.len(), 2);
        assert!(groups[0].built_in && !groups[1].built_in);
        assert_eq!(ids(&groups[0].rows), ["standard", "ptc", "cordis"]);
        assert_eq!(ids(&groups[1].rows), ["mine", "broken"]);

        // Coding Tools off hides the built-in PTC/Minimal cards, never custom ones.
        let filtered = section_groups(&state, false, false);
        assert_eq!(ids(&filtered[0].rows), ["standard", "cordis"]);
        assert_eq!(ids(&filtered[1].rows), ["mine", "broken"]);

        // The Creator entry is what keeps the custom group when it has no cards.
        let empty = AgentPresetSectionState {
            rows: vec![row("standard", None, true, None)],
            ..Default::default()
        };
        assert_eq!(section_groups(&empty, true, false).len(), 1);
        let with_creator = section_groups(&empty, true, true);
        assert_eq!(with_creator.len(), 2);
        assert!(with_creator[1].rows.is_empty() && with_creator[1].creator_entry);
    }

    #[test]
    fn card_tags_name_the_default_before_the_group() {
        let state = section().state;
        let groups = section_groups(&state, true, false);
        let built_in = &groups[0].rows;
        let custom = &groups[1].rows;
        assert_eq!(pill(&built_in[0], true), "New task default");
        assert_eq!(pill(&built_in[1], true), "Built-in");
        assert_eq!(pill(&custom[0], false), "Custom");
        // A failed preset keeps its group pill and adds the red badge and border.
        assert_eq!(pill(&custom[1], false), "Custom");
        assert_eq!(copy().t("brokenBadge").as_ref(), "Failed to load");
        assert_eq!(selection_action(&custom[1], &copy()), "Failed to load");
        assert_eq!(selection_action(&built_in[1], &copy()), "Set as new task default");
        assert_eq!(selection_action(&built_in[0], &copy()), "New task default");
    }

    #[test]
    fn default_write_targets_the_volatile_selection() {
        assert_eq!(
            default_preset_args("minimal"),
            json!({
                "ns": "agent-preset-registry",
                "ops": [{"op": "set", "path": ["selectedDefault"], "value": "minimal"}],
            })
        );
        // The oracle's user-initiated save carries no revision fence.
        assert!(default_preset_args("ptc").get("expectedRevision").is_none());
    }

    #[test]
    fn viewer_uses_the_published_name_else_the_id() {
        let named = BrowserAgentPresetDocument {
            agent_preset: "mine".into(),
            content: "plugins: []".into(),
            name: Some("Mine".into()),
            description: None,
        };
        assert_eq!(
            preset_view(named),
            PresetView {
                id: "mine".into(),
                title: "Mine".into(),
                content: "plugins: []".into(),
            }
        );
        let unnamed = BrowserAgentPresetDocument {
            agent_preset: "ptc".into(),
            content: "plugins: []".into(),
            name: None,
            description: None,
        };
        assert_eq!(preset_view(unnamed).title, "ptc");
    }
}
