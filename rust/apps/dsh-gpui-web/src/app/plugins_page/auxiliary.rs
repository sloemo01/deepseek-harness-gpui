//! The auxiliary model row on the page of the plugin that owns the task. It
//! edits the value the Models page edits.

use super::*;
use dsh_client_ui_settings_models::{
    AuxiliaryModelCard, AuxiliaryScope,
    section::{HostRpc, HostRpcFailure},
};

/// The bundles with a task, apart from the Timeline's, which has its own name.
const TITLES_BUNDLE: &str = "@deepseek-ai/dsh-experimental-session-titles-bundle";
const TIMELINE_BUNDLE: &str = "@deepseek-ai/dsh-timeline";
const REVIEW_BUNDLE: &str = "@deepseek-ai/dsh-experimental-auto-review";

const TASK_PAGES: [(&str, &str); 3] = [
    (TITLES_BUNDLE, "session-title"),
    (TIMELINE_BUNDLE, "timeline-report"),
    (REVIEW_BUNDLE, "auto-review"),
];

pub(super) type Cards = HashMap<&'static str, Entity<AuxiliaryModelCard>>;

impl PluginManagerSurface {
    /// Add the row under the settings of the open plugin page, while the plugin is on.
    pub(super) fn auxiliary_slot(
        &mut self,
        slots: &mut SlotContent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let View::Package { name, .. } = &self.navigation.view else {
            return;
        };
        let Some((bundle, task)) = TASK_PAGES
            .into_iter()
            .find(|(bundle, _)| *bundle == name.as_str())
        else {
            return;
        };
        let on = self
            .manager
            .snapshot()
            .packages
            .iter()
            .any(|pkg| pkg.name == bundle && pkg.enabled);
        if !on {
            // The Timeline's own settings keep this up for their bundle.
            if bundle != TIMELINE_BUNDLE {
                self.ledger.bundles.remove(bundle);
            }
            return;
        }
        let card = self
            .auxiliary_cards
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
            .clone();
        // The detail page shows bundle configs only for ledger bundles.
        self.ledger.bundles.insert(bundle.into());
        slots
            .bundle_configs
            .entry(bundle.into())
            .or_default()
            .push(card.into_any_element());
    }

    pub fn auxiliary_event(&mut self, name: &str, ns: Option<&str>, cx: &mut Context<Self>) {
        for card in self.auxiliary_cards.values() {
            card.update(cx, |card, cx| card.host_event(name, ns, cx));
        }
    }
}
