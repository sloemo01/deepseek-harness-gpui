//! The auxiliary model row on the page of the plugin that owns the task. It
//! edits the value the Models page edits.

use super::*;
use dsh_client_ui_settings_models::{
    AuxiliaryModelCard, AuxiliaryScope, builtin_titles,
    section::{HostRpc, HostRpcFailure},
};

/// The bundles with a task, apart from the Timeline's, which has its own name.
const TITLES_BUNDLE: &str = "@deepseek-ai/dsh-experimental-session-titles-bundle";
const TIMELINE_BUNDLE: &str = "@deepseek-ai/dsh-timeline";
const REVIEW_BUNDLE: &str = "@deepseek-ai/dsh-experimental-auto-review";
const TRANSLATION_BUNDLE: &str = super::super::cot_translation::BUNDLE;

const TASK_PAGES: [(&str, &str); 4] = [
    (TITLES_BUNDLE, "session-title"),
    (TIMELINE_BUNDLE, "timeline-report"),
    (REVIEW_BUNDLE, "auto-review"),
    (TRANSLATION_BUNDLE, "translation"),
];

/// The entry under "Built-in" for the chat titles the app makes itself.
pub(super) const TITLES_ITEM: &str = "auxiliary-model:session-title";
const TITLES_NS: &str = "auxiliary-model-session-title";

pub(super) type Cards = HashMap<&'static str, Entity<AuxiliaryModelCard>>;

impl PluginManagerSurface {
    /// List the built-in chat titles, unless the plugin that replaces them is
    /// on: its own page holds the choice then.
    pub(super) fn builtin_titles_item(&mut self) {
        self.ledger.items.retain(|item| item.id != TITLES_ITEM);
        if self.settings_served.contains(TITLES_NS) && !self.bundle_on(TITLES_BUNDLE) {
            self.ledger.items.push(OfficialItem {
                id: TITLES_ITEM.into(),
                label: builtin_titles(self.locale).0.into(),
                icon: None,
            });
        }
    }

    fn bundle_on(&self, bundle: &str) -> bool {
        self.manager
            .snapshot()
            .packages
            .iter()
            .any(|pkg| pkg.name == bundle && pkg.enabled)
    }

    /// Add the row under the settings of the open page: a plugin's while it is
    /// on, or the built-in titles' own.
    pub(super) fn auxiliary_slot(
        &mut self,
        slots: &mut SlotContent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.ledger.items.iter().any(|item| item.id == TITLES_ITEM) {
            let summary = gpui::div()
                .child(builtin_titles(self.locale).1)
                .into_any_element();
            slots.item_summaries.insert(TITLES_ITEM.into(), vec![summary]);
        }
        match &self.navigation.view {
            View::Item { id } if id == TITLES_ITEM => {
                let card = self.auxiliary_card("session-title", window, cx);
                let page = gpui::div()
                    .debug_selector(|| "builtin-titles-page".into())
                    .child(card)
                    .into_any_element();
                slots.item_pages.insert(TITLES_ITEM.into(), vec![page]);
            }
            View::Package { name, .. } => {
                let Some((bundle, task)) = TASK_PAGES
                    .into_iter()
                    .find(|(bundle, _)| *bundle == name.as_str())
                else {
                    return;
                };
                if !self.bundle_on(bundle) {
                    // The Timeline's own settings keep this up for their bundle.
                    if bundle != TIMELINE_BUNDLE {
                        self.ledger.bundles.remove(bundle);
                    }
                    return;
                }
                let card = self.auxiliary_card(task, window, cx);
                // The detail page shows bundle configs only for ledger bundles.
                self.ledger.bundles.insert(bundle.into());
                slots
                    .bundle_configs
                    .entry(bundle.into())
                    .or_default()
                    .push(card.into_any_element());
            }
            _ => {}
        }
    }

    fn auxiliary_card(
        &mut self,
        task: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<AuxiliaryModelCard> {
        self.auxiliary_cards
            .entry(task)
            .or_insert_with(|| {
                let rpc: HostRpc = Rc::new(|method, args| {
                    Box::pin(async move {
                        super::super::settings_host::rpc(method, args)
                            .await
                            .map_err(|error| HostRpcFailure {
                                code: error.code,
                                message: error.message,
                            })
                    })
                });
                cx.new(|cx| AuxiliaryModelCard::new(rpc, AuxiliaryScope::Task(task), window, cx))
            })
            .clone()
    }

    pub fn auxiliary_event(&mut self, name: &str, ns: Option<&str>, cx: &mut Context<Self>) {
        for card in self.auxiliary_cards.values() {
            card.update(cx, |card, cx| card.host_event(name, ns, cx));
        }
    }
}
