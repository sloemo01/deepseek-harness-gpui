//! `@` references share the manager's inventory, not the catalog of install targets.
use super::*;
use dsh_client_ui_core::composer::plugin::{format_plugin_mention, is_plugin_package_name};
use dsh_client_ui_plugin_manager::units::{
    u151b::view::resolve_text,
    u153b::{
        protocol::{LocalizedText, Metadata},
        wire,
    },
};
use serde_json::Value;

pub(super) const SOURCE: &str = "plugin";

#[derive(Default)]
pub(super) struct Catalog {
    generation: u64,
    pending: bool,
    installed: Option<Vec<(String, Metadata)>>,
}

fn installed(value: Value) -> Option<Vec<(String, Metadata)>> {
    Some(
        wire::bundles(value)
            .ok()?
            .into_iter()
            .filter(|b| b.installed && is_plugin_package_name(&b.name))
            .map(|b| (b.name, b.meta.unwrap_or_default()))
            .collect(),
    )
}

fn candidates(
    inventory: &[(String, Metadata)],
    query: &str,
    language: &str,
    section: &str,
) -> Vec<InputTriggerCandidate> {
    let needle = query.trim().to_lowercase();
    let contains = |value: &str| value.to_lowercase().contains(&needle);
    let matches = |text: &LocalizedText| match text {
        LocalizedText::Literal(value) => contains(value),
        LocalizedText::Translations { english, values } => {
            contains(english) || values.values().any(|v| contains(v))
        }
    };
    let resolve =
        |text: &LocalizedText| Some(resolve_text(text, language)).filter(|s| !s.is_empty());
    let mut rows: Vec<_> = inventory
        .iter()
        .filter(|(name, meta)| {
            needle.is_empty()
                || contains(name)
                || meta
                    .title
                    .iter()
                    .chain(meta.description.iter())
                    .any(matches)
        })
        .map(|(name, meta)| {
            let label = meta
                .title
                .as_ref()
                .and_then(resolve)
                .unwrap_or_else(|| name.clone());
            let mut row = InputTriggerCandidate::new(name.clone());
            row.value = format_plugin_mention(name, Some(&label));
            row.label = Some(label);
            row.description = meta.description.as_ref().and_then(resolve);
            row.section = Some(section.to_owned());
            row.icon = Some(InputTriggerCandidateIcon::Glyph("plugin-pinwheel-outline"));
            row
        })
        .collect();
    rows.sort_by_cached_key(|row| {
        (
            !row.display_label().to_lowercase().starts_with(&needle),
            row.name.clone(),
        )
    });
    rows
}

impl Trigger {
    pub(in crate::app) fn invalidate_plugins(&mut self) {
        self.plugins = Catalog {
            generation: self.plugins.generation.wrapping_add(1),
            ..Default::default()
        };
        if self.state.open && self.state.groups.iter().any(|group| group.source == SOURCE) {
            self.state = menu_reduce(
                &self.state,
                MenuEvent::SourceSettled {
                    generation: self.state.generation,
                    source: SOURCE.into(),
                    items: Vec::new(),
                },
            );
        }
    }
}

impl Hero {
    fn settle_plugins(&mut self, hit: &TriggerHit, cx: &App) {
        let items = candidates(
            self.trigger
                .plugins
                .installed
                .as_deref()
                .unwrap_or_default(),
            &hit.query,
            locale(cx).code(),
            &cx.t("pluginManager", "pluginReferenceSection"),
        );
        self.trigger.state = menu_reduce(
            &self.trigger.state,
            MenuEvent::SourceSettled {
                generation: self.trigger.state.generation,
                source: SOURCE.into(),
                items,
            },
        );
    }

    pub(super) fn plugin_candidates(
        &mut self,
        hit: &TriggerHit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.trigger.plugins.installed.is_some() {
            self.settle_plugins(hit, cx);
            return;
        }
        if self.trigger.plugins.pending {
            return;
        }
        self.trigger.plugins.pending = true;
        let generation = self.trigger.plugins.generation;
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<Value>("pluginManager/listBundles", json!({}))
                .await
                .ok()
                .and_then(installed);
            let _ = owner.update_in(cx, |hero, window, cx| {
                if generation != hero.trigger.plugins.generation {
                    return;
                }
                hero.trigger.plugins.pending = false;
                hero.trigger.plugins.installed = result;
                if let Some(hit) = hero.trigger.state.hit.clone()
                    && hero.trigger.state.open
                    && hit.trigger == TriggerChar::At
                {
                    hero.settle_plugins(&hit, cx);
                    hero.sync_composer(window, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installed_even_if_disabled_and_searches_all_translations() {
        let bundle = |name: &str, installed: bool, meta: Value| {
            json!({
                "name":name, "official":false,"availability":"profile","installed":installed,
                "optional":true,"removable":true,"enabled":false,"rows":[],"meta":meta
            })
        };
        let inventory = installed(json!([
            bundle(
                "a",
                true,
                json!({"description":{"en":"tool", "fr":"Recherche"}})
            ),
            bundle(
                "z",
                true,
                json!({"title":{"en":"Tool ]", "fr":"Recherche"}})
            ),
            bundle("@scope/x", true, json!({})),
            bundle("bad/sub", true, json!({})),
            bundle("other", false, json!({}))
        ]))
        .unwrap();
        assert_eq!(inventory.len(), 3);
        let rows = candidates(&inventory, " RECH ", "en", "Plugins");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].display_label(), "a");
        assert_eq!(rows[0].description.as_deref(), Some("tool"));
        assert_eq!(rows[1].value.as_deref(), Some(r"@[Tool \]](dsh-plugin:z)"));
        let rows = candidates(&inventory, "rech", "fr", "Extensions");
        assert_eq!(rows[0].name, "z");
        assert_eq!(rows[0].display_label(), "Recherche");
        assert_eq!(rows[0].section.as_deref(), Some("Extensions"));
        assert_eq!(
            candidates(&inventory, "@scope/", "fr", "Extensions")[0].display_label(),
            "@scope/x"
        );
    }
}
