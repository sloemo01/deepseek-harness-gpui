//! Shared connector-account controls use the active client catalog. Registrants
//! supply their own literal text or language map, never a catalog identifier.
use std::{collections::BTreeMap, fmt};

use dsh_client_ui_core::locale::MessageCatalog;
use dsh_ui_prelude::Locale;
use serde::Deserialize;

const NS: &str = "connectorAccount";

pub(super) fn t(locale: Locale, name: &str) -> &'static str {
    MessageCatalog::new(locale).lookup(NS, name).unwrap_or("")
}

#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub(super) enum LocalizedText {
    Plain(String),
    Localized(BTreeMap<String, String>),
}

// Host text may contain private account information, even in inactive locales.
impl fmt::Debug for LocalizedText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LocalizedText(..)")
    }
}

impl LocalizedText {
    pub(super) fn resolve(&self, locale: Locale) -> &str {
        // Match resolveText: explicit empty strings win over English. Never
        // select an unrelated language when a malformed map omits English.
        let value = match self {
            Self::Plain(text) => text.as_str(),
            Self::Localized(map) => map
                .get(locale.code())
                .or_else(|| map.get("en"))
                .map_or("", String::as_str),
        };
        // A sign-in link belongs to the Host flow, not a badge, button, or
        // notice. Drop the whole field, including query and fragment text.
        if contains_link(value) { "" } else { value }
    }
}

fn contains_link(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "//",
        "\\\\",
        "http:",
        "https:",
        "www.",
        "mailto:",
        "data:text/",
        "javascript:",
        "%3a%2f%2f",
    ]
    .iter()
    .any(|part| lower.contains(part))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_client_ui_core::locale::MESSAGES;
    use serde_json::{from_value, json};

    #[test]
    fn every_shared_control_uses_the_registered_translation() {
        for locale in Locale::ALL {
            for name in [
                "close",
                "action.cancel",
                "activation.later",
                "failure.details",
                "notice.action-failed",
            ] {
                let direct = MESSAGES
                    .iter()
                    .find(|row| (row.0, row.1, row.2) == (NS, locale.code(), name))
                    .unwrap()
                    .3;
                assert!(!direct.is_empty());
                assert_eq!(t(locale, name), direct);
                assert_eq!(direct.contains("{details}"), name == "failure.details");
            }
        }
    }

    #[test]
    fn package_copy_preserves_empty_strings_and_uses_only_english_as_fallback() {
        let plain: LocalizedText = from_value(json!("close")).unwrap();
        assert_eq!(plain.resolve(Locale::Ja), "close");
        let map: LocalizedText = from_value(json!({"en":"Default", "ja":"確認", "de":""})).unwrap();
        assert_eq!(map.resolve(Locale::Ja), "確認");
        assert_eq!(map.resolve(Locale::De), "");
        assert_eq!(map.resolve(Locale::Pt), "Default");
        let missing: LocalizedText = from_value(json!({"es":"Texto"})).unwrap();
        assert_eq!(missing.resolve(Locale::En), "");
        assert!(from_value::<LocalizedText>(json!({"en":false})).is_err());
    }

    #[test]
    fn private_links_never_become_visible_copy_or_debug_output() {
        for value in [
            "Open HTTPS://example.invalid/verify",
            "(//example.invalid)",
            "app://example.invalid",
            "www.example.invalid",
            "https%3A%2F%2Fexample.invalid",
        ] {
            let plain = LocalizedText::Plain(value.into());
            assert_eq!(plain.resolve(Locale::En), "");
            let map: LocalizedText = from_value(json!({"en":value,"fr":"Bonjour"})).unwrap();
            assert_eq!(map.resolve(Locale::Ru), "");
            assert_eq!(map.resolve(Locale::Fr), "Bonjour");
            assert_eq!(format!("{map:?}"), "LocalizedText(..)");
        }
    }
}
