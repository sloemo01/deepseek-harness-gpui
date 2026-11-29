//! Oracle locale-completeness invariants over the embedded catalog.
//!
//! The catalog rows are copied mechanically from the React client oracle
//! (`packages/client` dictionaries, executed through the oracle's own tsx
//! loader). The oracle enforces these invariants at registration time; this
//! suite pins them against the generated table so a regeneration cannot
//! silently drop a language, a key, or a placeholder.

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use dsh_client_ui_core::locale::{MESSAGES, NAMESPACES};

    const LANGUAGES: [&str; 8] = ["en", "zh", "ja", "es", "fr", "de", "ru", "pt"];

    fn placeholders(message: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut rest = message;
        while let Some(start) = rest.find('{') {
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else {
                break;
            };
            let name = &after[..end];
            if !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                out.insert(name.to_owned());
            }
            rest = &after[end + 1..];
        }
        out
    }

    fn catalog() -> BTreeMap<(&'static str, &'static str), BTreeMap<&'static str, &'static str>> {
        let mut table: BTreeMap<(&str, &str), BTreeMap<&str, &str>> = BTreeMap::new();
        for (ns, lang, key, message) in MESSAGES {
            let by_key = table.entry((*ns, *lang)).or_default();
            assert!(
                by_key.insert(*key, *message).is_none(),
                "duplicate row {ns}/{lang}/{key}"
            );
        }
        table
    }

    #[test]
    fn every_declared_namespace_has_rows() {
        let table = catalog();
        for ns in NAMESPACES {
            assert!(
                table.keys().any(|(row_ns, _)| row_ns == ns),
                "namespace {ns} declares no rows"
            );
        }
    }

    #[test]
    fn every_namespace_covers_all_eight_languages_with_identical_keys() {
        let table = catalog();
        let mut namespaces: BTreeSet<&str> = BTreeSet::new();
        for (ns, _) in table.keys() {
            namespaces.insert(*ns);
        }
        for ns in namespaces {
            let reference = table
                .get(&(ns, "en"))
                .unwrap_or_else(|| panic!("namespace {ns} missing the en dictionary"));
            assert!(!reference.is_empty(), "namespace {ns}/en is empty");
            for lang in LANGUAGES {
                let dict = table
                    .get(&(ns, lang))
                    .unwrap_or_else(|| panic!("namespace {ns} missing the {lang} dictionary"));
                let missing: BTreeSet<_> = reference
                    .keys()
                    .filter(|key| !dict.contains_key(**key))
                    .collect();
                let extra: BTreeSet<_> = dict
                    .keys()
                    .filter(|key| !reference.contains_key(**key))
                    .collect();
                assert!(
                    missing.is_empty() && extra.is_empty(),
                    "namespace {ns}/{lang} key set differs from en: missing {missing:?} extra {extra:?}"
                );
            }
        }
    }

    #[test]
    fn placeholders_match_the_en_reference() {
        let table = catalog();
        for ((ns, lang), dict) in &table {
            if *lang == "en" {
                continue;
            }
            let reference = table.get(&(*ns, "en")).expect("en dictionary");
            for (key, message) in dict {
                let expected = placeholders(reference.get(key).expect("key parity"));
                let actual = placeholders(message);
                assert_eq!(
                    actual, expected,
                    "namespace {ns}/{lang}/{key} placeholders differ from en"
                );
            }
        }
    }

    #[test]
    fn catalog_scale_matches_the_oracle_generation() {
        // Regression floor against a truncated regeneration: the oracle
        // extraction carries 25,224 rows over 66 namespaces. Exact copy parity
        // is re-verified against the oracle by the generator; these floors
        // catch accidental table loss without pinning legitimate growth.
        assert!(
            MESSAGES.len() >= 25_000,
            "catalog row count {} fell below the oracle generation floor",
            MESSAGES.len()
        );
        assert!(
            NAMESPACES.len() >= 66,
            "namespace count {} fell below the oracle generation floor",
            NAMESPACES.len()
        );
    }

    #[test]
    fn representative_oracle_copy_is_verbatim() {
        // Spot-pinned exact oracle rows across languages; regeneration drift in
        // any of these is a copy bug, never legitimate evolution.
        let table = catalog();
        let pinned: &[(&str, &str, &str, &str)] = &[
            ("settings.locale", "en", "language.title", "Language"),
            ("settings.locale", "zh", "language.title", "语言"),
            ("settings.locale", "ja", "language.title", "言語"),
            ("settings.locale", "es", "language.title", "Idioma"),
            ("settings.locale", "fr", "language.title", "Langue"),
            ("settings.locale", "de", "language.title", "Sprache"),
            ("settings.locale", "ru", "language.title", "Язык"),
            ("settings.locale", "pt", "language.title", "Idioma"),
            (
                "common",
                "en",
                "copy.optionsHint",
                "{action}; right-click for copy options",
            ),
            (
                "common",
                "zh",
                "copy.optionsHint",
                "{action}；右键点击可选择复制方式",
            ),
            (
                "common",
                "en",
                "markdown.truncatedCharacters",
                "… truncated at {total} characters",
            ),
        ];
        for (ns, lang, key, expected) in pinned {
            let dict = table
                .get(&(*ns, *lang))
                .unwrap_or_else(|| panic!("namespace {ns} missing {lang}"));
            assert_eq!(
                dict.get(key).copied(),
                Some(*expected),
                "namespace {ns}/{lang}/{key} drifted from the oracle copy"
            );
        }
    }

    #[test]
    fn settings_locale_keys_exist_in_every_language() {
        let table = catalog();
        for lang in LANGUAGES {
            let dict = table
                .get(&("settings.locale", lang))
                .unwrap_or_else(|| panic!("settings.locale missing {lang}"));
            assert!(
                dict.contains_key("language.title"),
                "settings.locale/{lang} missing language.title"
            );
        }
    }

    #[test]
    fn common_namespace_fallback_keys_exist_in_every_language() {
        let table = catalog();
        for key in ["ok", "cancel", "close", "copy", "loading", "retry"] {
            for lang in LANGUAGES {
                let dict = table
                    .get(&("common", lang))
                    .unwrap_or_else(|| panic!("common missing {lang}"));
                assert!(
                    dict.contains_key(key),
                    "common/{lang} missing fallback key {key}"
                );
            }
        }
    }
}
