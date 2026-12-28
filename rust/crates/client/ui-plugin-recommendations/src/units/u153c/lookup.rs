//! Reads an answer of `pluginRecommendations/describe`.
use super::*;

impl LocalizedText {
    fn from_wire(value: &Value) -> Option<Self> {
        if let Some(text) = value.as_str() {
            return Some(Self::Plain(text.into()));
        }
        let english = value.get("en")?.as_str()?.to_owned();
        let others = value.as_object()?.iter().filter(|(language, _)| language.as_str() != "en");
        let translations = others
            .map(|(language, text)| Some((language.clone(), text.as_str()?.to_owned())))
            .collect::<Option<_>>()?;
        Some(Self::Localized { english, translations })
    }
}

impl Description {
    /// `None` for a malformed answer, which counts as none.
    pub fn from_wire(value: &Value) -> Option<Self> {
        let availability = match value.get("status")?.as_str()? {
            "refused" => return Some(Self::Refused(Reason::from_wire(value.get("reason")?.as_str()?))),
            "installable" => Availability::Installable,
            "available" => Availability::Installed {
                enabled: value.get("enabled")?.as_bool()?,
                connector: value.get("connector").map_or(Some(false), Value::as_bool)?,
            },
            _ => return None,
        };
        Some(Self::Known(CatalogDetails {
            title: LocalizedText::from_wire(value.get("title")?)?,
            description: LocalizedText::from_wire(value.get("description")?)?,
            icon: value.get("icon").and_then(Value::as_str).map(str::to_owned),
            availability,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_ui_prelude::serde_json::json;

    /// A card for `example` and what the server answers about it.
    struct Desk {
        card: Card,
        catalog: Catalog,
    }

    impl Desk {
        fn new(answer: Value) -> Self {
            let card = Card::new("Example".into(), &json!({ "name": "example" }), None, |_| false);
            let mut desk = Self { card, catalog: Catalog::default() };
            desk.answer(answer);
            desk
        }

        fn answer(&mut self, answer: Value) {
            let lookup = self.card.begin_lookup().unwrap();
            assert!(self.card.finish_lookup(lookup, Description::from_wire(&answer), &mut self.catalog));
        }

        fn decide(&mut self, phase: &str, data: Value) {
            self.card.set_decision(Some(Decision::from_record(phase.into(), Some(&data))));
        }

        fn view(&self) -> Projection<'_> {
            self.card.project(&self.catalog)
        }

        fn begin(&mut self, verb: Verb) -> bool {
            self.card.begin_action(verb, true, &self.catalog).is_ok()
        }

        fn run(&mut self, verb: Verb, outcome: Outcome) -> Option<&'static str> {
            assert!(self.begin(verb));
            let finished = self.card.finish_action(outcome);
            assert!(finished.lookup.is_some());
            finished.toast
        }
    }

    fn available(enabled: bool) -> Value {
        json!({ "status": "available", "title": "Example", "description": "Test", "enabled": enabled })
    }

    fn connector(enabled: bool) -> Value {
        let mut answer = available(enabled);
        answer["connector"] = true.into();
        answer
    }

    fn installable() -> Value {
        json!({ "status": "installable", "title": { "en": "Title", "de": "Titel" }, "description": "Test", "icon": "data:x" })
    }

    fn failed(data: Value) -> Outcome {
        Outcome::Settled(Decision::from_record("failed".into(), Some(&data)))
    }

    #[test]
    fn an_older_answer_changes_nothing_and_a_refusal_goes_before_the_catalog() {
        let mut desk = Desk::new(available(false));
        let (stale, current) = (desk.card.begin_lookup().unwrap(), desk.card.begin_lookup().unwrap());
        let refused = Description::Refused(Reason::Unavailable);
        assert!(!desk.card.finish_lookup(stale, Some(refused.clone()), &mut desk.catalog));
        assert_eq!(desk.view().primary, Some(Verb::Enable));
        assert!(desk.card.finish_lookup(current, Some(refused), &mut desk.catalog));
        let view = desk.view();
        assert_eq!((view.warning, view.retry, view.dismiss, view.primary), (Some("unavailable"), true, false, None));
        assert!(!desk.begin(Verb::Enable) && !desk.begin(Verb::Dismiss));
    }

    #[test]
    fn a_lost_answer_leaves_what_the_catalog_knows() {
        let mut desk = Desk::new(available(false));
        desk.answer(json!({ "status": "available" }));
        assert_eq!((desk.view().primary, desk.view().dismiss), (Some(Verb::Enable), true));

        let mut unknown = Desk::new(json!(null));
        assert!(unknown.view().info.is_none() && unknown.view().page.is_none());
        assert!(!unknown.view().loading && !unknown.view().dismiss && !unknown.begin(Verb::Enable));
        let next = unknown.card.reconnected().unwrap();
        let answer = Description::from_wire(&available(false));
        assert!(unknown.card.finish_lookup(next, answer, &mut unknown.catalog));
        assert_eq!(unknown.view().primary, Some(Verb::Enable));
    }

    #[test]
    fn an_enabled_connector_offers_its_account_until_the_card_failed_or_was_dismissed() {
        let mut desk = Desk::new(connector(true));
        assert!(desk.view().connect && desk.view().primary.is_none() && !desk.view().dismiss);
        for phase in ["failed", "dismissed"] {
            desk.decide(phase, json!({}));
            assert!(!desk.view().connect, "{phase}");
        }
        desk.card.set_decision(None);
        desk.answer(available(true));
        assert!(!desk.view().connect);
    }

    #[test]
    fn a_connector_is_installed_first_and_its_scripts_need_a_second_yes() {
        let mut desk = Desk::new(installable());
        assert_eq!(desk.card.icon(&desk.catalog), Some("data:x"));
        assert_eq!(desk.view().info.unwrap().title.resolve("de"), "Titel");
        assert_eq!(desk.view().page, Some(Gesture::OpenConnector("example".into())));
        assert_eq!((desk.view().label, desk.begin(Verb::Approve)), ("install", false));
        assert!(desk.begin(Verb::Enable));
        assert_eq!((desk.view().label, desk.view().dismiss, desk.begin(Verb::Enable)), ("installing", false, false));
        let builds = json!({ "pendingBuilds": ["a", "b"] });
        assert_eq!(desk.card.finish_action(failed(builds.clone())).toast, None);
        desk.decide("failed", builds);
        let view = desk.view();
        assert_eq!((view.builds, view.status, view.alert), (&["a".to_owned(), "b".to_owned()][..], Some("builds-blocked"), None));
        assert_eq!((view.primary, view.label), (Some(Verb::Approve), "approveBuilds"));
        assert_eq!(desk.run(Verb::Approve, failed(json!({}))), Some("installFailedToast"));
        desk.decide("failed", json!({ "pendingBuilds": [false] }));
        assert_eq!((desk.view().status, desk.view().primary), (Some("install-failed"), Some(Verb::Enable)));
    }

    #[test]
    fn a_connector_not_yet_looked_up_has_no_page_to_open() {
        let card = |known: bool| Card::new("X".into(), &json!({ "name": "example" }), None, move |_| known);
        let catalog = Catalog::default();
        assert_eq!(card(true).project(&catalog).page, None);
        assert_eq!(card(false).project(&catalog).page, Some(Gesture::OpenDetails("example".into())));
    }

    #[test]
    fn a_failure_shows_as_a_message_and_leaves_the_button_to_try_again() {
        let mut desk = Desk::new(available(false));
        assert_eq!(desk.card.begin_action(Verb::Enable, false, &desk.catalog), Err(Some("enableFailedToast")));
        assert_eq!(desk.card.begin_action(Verb::Dismiss, false, &desk.catalog), Err(Some("dismissFailedToast")));
        assert_eq!(desk.run(Verb::Enable, failed(json!({ "errorCode": "x" }))), Some("enableFailedToast"));
        desk.decide("failed", json!({ "errorCode": "x" }));
        let view = desk.view();
        assert_eq!((view.status, view.alert, view.warning, view.label), (None, None, None, "retry"));
        assert_eq!(desk.run(Verb::Enable, Outcome::Lost), Some("transport"));
        assert_eq!(desk.run(Verb::Enable, Outcome::Unconfirmed), None);
        assert_eq!(desk.view().alert, Some("unconfirmed"));
    }

    #[test]
    fn a_message_of_an_action_goes_with_the_first_answer_after_a_reconnect() {
        let mut desk = Desk::new(available(false));
        assert_eq!(desk.run(Verb::Enable, Outcome::Refused("access-denied".into())), None);
        desk.answer(available(false));
        assert_eq!(desk.view().alert, Some("access-denied"));
        desk.card.reconnected().unwrap();
        desk.answer(available(false));
        assert_eq!(desk.view().alert, None);
    }

    #[test]
    fn the_buttons_wait_while_the_service_reloads() {
        let mut desk = Desk::new(available(false));
        assert_eq!(desk.run(Verb::Enable, Outcome::Refused("closing".into())), Some("closing"));
        assert!(desk.view().loading && !desk.begin(Verb::Enable));
        desk.answer(available(false));
        assert!(!desk.view().loading && desk.begin(Verb::Enable));
    }

    #[test]
    fn a_version_that_does_not_fit_is_the_cards_one_line() {
        let mut desk = Desk::new(available(false));
        desk.decide("failed", json!({ "errorCode": "incompatible-version" }));
        assert_eq!((desk.view().warning, desk.view().alert), (Some("version-error"), None));
        assert_eq!(desk.run(Verb::Enable, Outcome::Unconfirmed), Some("unconfirmed"));
        assert_eq!(desk.view().warning, Some("version-error"));
    }

    #[test]
    fn a_settled_card_offers_nothing_and_names_only_a_needed_restart() {
        let mut desk = Desk::new(available(false));
        for (phase, data, status) in [
            ("enabled", json!({}), None),
            ("enabled", json!({ "application": "restart-required" }), Some("restart-required")),
            ("already-enabled", json!({}), None),
            ("dismissed", json!({}), None),
        ] {
            desk.decide(phase, data);
            let view = desk.view();
            assert_eq!((view.status, view.dismiss, view.primary), (status, false, None), "{phase}");
        }
    }

    #[test]
    fn details_without_a_plugin_name_give_no_card() {
        for details in [json!({}), json!({ "name": 1 }), json!({ "name": "" })] {
            let mut card = Card::new("X".into(), &details, None, |_| true);
            assert!(card.name().is_none() && card.begin_lookup().is_none());
        }
    }
}
