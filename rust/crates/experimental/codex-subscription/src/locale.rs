//! Pinned src/locales/{en,zh,de,es,fr,ja,pt,ru}.js, including connectorAccountEnglish.
use std::{collections::BTreeMap, sync::LazyLock};
type Tables = BTreeMap<String, BTreeMap<String, String>>;
static TABLES: LazyLock<Tables> =
    LazyLock::new(|| serde_json::from_str(include_str!("locales.json")).unwrap_or_default());

pub fn text<'a>(locale: &str, key: &'a str) -> &'a str {
    let language = locale.split(['-', '_']).next().unwrap_or("en");
    [language, "en"]
        .into_iter()
        .find_map(|lang| TABLES.get(lang)?.get(key))
        .map(String::as_str)
        .unwrap_or(key)
}

#[test]
fn every_locale_has_the_complete_dictionary() {
    assert_eq!(TABLES.len(), 8);
    for table in TABLES.values() {
        assert_eq!(table.len(), 909);
        assert!(table.keys().eq(TABLES["en"].keys()));
    }
    assert_eq!(text("zh-CN", "speedTitle"), text("zh", "speedTitle"));
    assert_eq!(text("und", "speedTitle"), "Speed");
}
