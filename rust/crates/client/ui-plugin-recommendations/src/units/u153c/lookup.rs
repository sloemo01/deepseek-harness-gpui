//! Decode the catalog response before updating a mounted card's lookup.
use super::*;

impl LocalizedText {
    fn from_wire(value: &Value) -> Option<Self> {
        if let Some(text) = value.as_str() {
            return Some(Self::Plain(text.into()));
        }
        let english = value.get("en")?.as_str()?.to_owned();
        let translations = value
            .as_object()?
            .iter()
            .filter(|(lang, _)| lang.as_str() != "en")
            .map(|(lang, value)| Some((lang.clone(), value.as_str()?.to_owned())))
            .collect::<Option<_>>()?;
        Some(Self::Localized {
            english,
            translations,
        })
    }
}

impl Description {
    /// A malformed answer is a lost lookup, never permission to act.
    pub fn from_wire(value: &Value) -> Option<Self> {
        let status = value.get("status")?.as_str()?;
        if status == "refused" {
            return Some(Self::Refused(match value.get("reason")?.as_str()? {
                "unknown" => Reason::Unknown,
                "access-denied" => Reason::AccessDenied,
                "not-live-root" => Reason::NotLiveRoot,
                "closing" => Reason::Closing,
                _ => Reason::Unavailable,
            }));
        }
        let title = LocalizedText::from_wire(value.get("title")?)?;
        let description = LocalizedText::from_wire(value.get("description")?)?;
        match status {
            "installable" => Some(Self::Installable { title, description }),
            "available" => Some(Self::Available(CatalogDetails {
                title,
                description,
                enabled: value.get("enabled")?.as_bool()?,
                connector: match value.get("connector") {
                    None => false,
                    Some(v) => v.as_bool()?,
                },
            })),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_ui_prelude::serde_json::json;

    fn card() -> (Card, Catalog) {
        (
            Card::new("Example".into(), &json!({"name":"example"}), None),
            Catalog::default(),
        )
    }

    fn lookup(card: &mut Card, catalog: &mut Catalog, answer: Value) {
        let generation = card.begin_lookup().unwrap();
        assert!(card.finish_lookup(generation, Description::from_wire(&answer), catalog));
    }

    #[test]
    fn connect_only_on_enabled_connector_without_failed_or_dismissed_decision() {
        let (mut card, mut cache) = card();
        lookup(
            &mut card,
            &mut cache,
            json!({"status":"available","title":"Example","description":"Test","enabled":true,"connector":true}),
        );
        assert!(card.project(&cache).connect);
        assert!(!card.begin_action(Verb::Enable, &cache));
        for phase in ["failed", "dismissed"] {
            card.set_decision(Some(Decision::from_record(phase.into(), None)));
            assert!(!card.project(&cache).connect);
        }
        card.set_decision(None);
        lookup(
            &mut card,
            &mut cache,
            json!({"status":"available","title":"Example","description":"Test","enabled":true}),
        );
        assert!(!card.project(&cache).connect);
    }

    #[test]
    fn installation_replaces_cached_catalog_and_approval_is_a_separate_gesture() {
        let (mut card, mut cache) = card();
        lookup(
            &mut card,
            &mut cache,
            json!({"status":"available","title":"Example","description":"Test","enabled":true,"connector":true}),
        );
        lookup(
            &mut card,
            &mut cache,
            json!({"status":"installable","title":{"en":"Title"},"description":"Test"}),
        );
        assert_eq!(card.project(&cache).label, "install");
        assert!(!card.begin_action(Verb::Approve, &cache));
        assert!(card.begin_action(Verb::Enable, &cache));
        assert_eq!(card.project(&cache).label, "installing");
        assert!(card.finish_action(ActionResult::Answered).is_some());
        card.set_decision(Some(Decision::from_record(
            "failed".into(),
            Some(&json!({"pendingBuilds":["a","b"]})),
        )));
        let view = card.project(&cache);
        assert_eq!(view.builds, ["a", "b"]);
        assert_eq!(view.status, Some("builds-blocked"));
        assert_eq!(view.primary.as_str(), "approve");
        assert_eq!(view.label, "approveBuilds");
        assert!(!card.begin_action(Verb::Enable, &cache));
        assert!(card.begin_action(Verb::Approve, &cache));
        assert!(!card.begin_action(Verb::Approve, &cache));
        assert!(card.finish_action(ActionResult::Lost).is_some());
        card.set_decision(Some(Decision::from_record(
            "failed".into(),
            Some(&json!({"pendingBuilds":[false]})),
        )));
        assert_eq!(card.project(&cache).status, Some("install-failed"));
        assert!(!card.begin_action(Verb::Approve, &cache));
    }

    #[test]
    fn all_languages_explain_persistent_script_approval_and_actions() {
        for lang in [
            Locale::En,
            Locale::Zh,
            Locale::De,
            Locale::Es,
            Locale::Fr,
            Locale::Ja,
            Locale::Pt,
            Locale::Ru,
        ] {
            for text in [
                "install",
                "installing",
                "connect",
                "builds-blocked",
                "approveBuilds",
                "install-failed",
            ] {
                assert!(locales::lookup(lang, text).is_some_and(|t| !t.is_empty()));
            }
        }
    }
}
