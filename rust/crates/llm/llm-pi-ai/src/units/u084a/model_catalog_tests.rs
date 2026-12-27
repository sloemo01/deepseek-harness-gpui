use super::*;

const FIXTURE: &str = r#"{"providers":[
    {"id":"z","name":"First","allModelCount":2,"hasOAuth":true,"oauthName":"Example",
     "chatModels":[
        {"id":"m2","provider":"z","name":"Two","api":"mock","reasoning":true,
         "cost":{"output":0.0000000123456789,"input":17,"extra":[2,null]},
         "compat":{"nested":{"z":true,"a":false}},"future":{"b":1,"a":2}},
        {"id":"m1","provider":"z","name":"One","api":"mock"}]},
    {"id":"skip","name":"Other","allModelCount":1,"chatModels":[  ]},
    {"id":"empty","name":"Empty","chatModels":[  ]},
    {"id":"missing","name":"Missing"},
    {"id":"skip2","name":"Other","allModelCount":2},
    {"id":"a","name":"Last","chatModels":[
        {"id":"x","provider":"a","name":"X","api":"mock"}]}
]}"#;

fn eager(json: &str) -> Vec<PiAiCatalogProvider> {
    serde_json::from_str::<EmbeddedCatalog<PiAiCatalogProvider>>(json)
        .unwrap()
        .providers
        .into_iter()
        .filter(PiAiCatalogProvider::serves_chat)
        .collect()
}

#[test]
fn directory_is_cold_and_single_route_lookups_share_one_parse() {
    let catalog = Catalog::parse(FIXTURE).unwrap();
    let ids: Vec<_> = catalog
        .entries
        .iter()
        .map(|entry| entry.descriptor.id.as_str())
        .collect();
    assert_eq!(ids, ["z", "empty", "missing", "a"]);
    assert!(catalog.descriptor("skip").is_none());
    assert!(catalog.provider("absent").is_none());
    let descriptor = catalog.descriptor("z").unwrap();
    assert!(descriptor.has_oauth);
    assert_eq!(descriptor.oauth_name.as_deref(), Some("Example"));
    assert!(descriptor.chat_models.is_empty());
    assert!(
        catalog
            .entries
            .iter()
            .all(|entry| entry.loaded.get().is_none())
    );
    let first = catalog.provider("z").unwrap();
    assert!(std::ptr::eq(first, catalog.provider("z").unwrap()));
    assert_eq!(first.chat_models[0].id, "m2");
    assert_eq!(first.chat_models[1].id, "m1");
    assert_eq!(
        serde_json::to_vec(first).unwrap(),
        serde_json::to_vec(&eager(FIXTURE)[0]).unwrap()
    );
    assert!(catalog.entries[0].loaded.get().is_some());
    assert!(
        catalog.entries[1..]
            .iter()
            .all(|entry| entry.loaded.get().is_none())
    );
    assert!(catalog.full.get().is_none());
    assert_eq!(catalog.providers(), eager(FIXTURE));
    assert!(std::ptr::eq(first, catalog.provider("z").unwrap()));
    assert!(std::ptr::eq(
        &catalog.providers()[3],
        catalog.provider("a").unwrap()
    ));
    assert!(catalog.entries[3].loaded.get().is_none());
}

#[test]
fn bulk_first_reuses_the_slice_and_preserves_every_snapshot_field() {
    let catalog = Catalog::parse(CATALOG_JSON).unwrap();
    let expected = eager(CATALOG_JSON);
    let full = catalog.providers();
    assert_eq!(full.len(), expected.len());
    for (provider, original) in full.iter().zip(expected) {
        assert!(std::ptr::eq(
            provider,
            catalog.provider(&provider.id).unwrap()
        ));
        assert_eq!(
            serde_json::to_vec(provider).unwrap(),
            serde_json::to_vec(&original).unwrap()
        );
        let mut descriptor = original;
        descriptor.chat_models.clear();
        assert_eq!(catalog.descriptor(&provider.id), Some(&descriptor));
    }
    assert!(
        catalog
            .entries
            .iter()
            .all(|entry| entry.loaded.get().is_none())
    );
}

#[test]
fn malformed_or_duplicate_provider_fields_are_not_treated_as_defaults() {
    for fields in [
        r#""chatModels":null"#,
        r#""chatModels":{}"#,
        r#""chatModels":[],"chatModels":[]"#,
        r#""name":"again"#,
        r#""allModelCount":"1"#,
    ] {
        let json = format!(r#"{{"providers":[{{"id":"x","name":"X",{fields}}}]}}"#);
        assert!(serde_json::from_str::<EmbeddedCatalog<PiAiCatalogProvider>>(&json).is_err());
        assert!(Catalog::parse(&json).is_err());
    }
}
