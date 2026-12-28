//! Import identities must match the original host across copies, sessions and cold retries.
use super::*;
use serde_json::json;

const PLAN: &str = r#"{"format":"dsh-timeline-tree","version":1,"title":"Plan","tasks":[]}"#;

fn request(id: &str, content: &str) -> UserEdit {
    UserEdit::Import {
        session_id: "s".into(),
        id: id.into(),
        content: content.into(),
        copy: false,
        continue_work: false,
    }
}

#[test]
fn canonical_content_and_copy_ids_match_rc4() {
    let plan = Checkpoint::from_string(PLAN).unwrap();
    assert_eq!(
        import_id(&plan, "first", false).unwrap(),
        "tree-e68d8f8855a14511"
    );
    assert_eq!(
        import_id(&plan, "copy-1", true).unwrap(),
        "tree-15a48be07764967c"
    );
    let normalized = Checkpoint::from_json(json!({
        "metadata":{"sourceSessionId":"elsewhere"},"version":1,"tasks":[],
        "title":"  Plan ","format":"dsh-timeline-tree","elapsedMs":0,"description":""
    }))
    .unwrap();
    assert_eq!(
        import_id(&normalized, "other", false).unwrap(),
        "tree-e68d8f8855a14511"
    );
    let nested = Checkpoint::from_json(json!({
        "format":"dsh-timeline-tree","version":1,"title":"Plan","elapsedMs":500,
        "tasks":[{"id":"root","title":"Root"},{"id":"item","title":"Item","parent":"root","weight":1.5}],
        "discussions":[{"task":"item","text":" Hello ","createdAt":1}]
    })).unwrap();
    assert_eq!(
        import_id(&nested, "first", false).unwrap(),
        "tree-22519b7000acc9b6"
    );
}

#[test]
fn checkpoint_identity_uses_javascript_number_spelling() {
    let mut bytes = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut bytes, CheckpointFormat);
    [-0.0, 1.0, 0.000001, 0.0000001, 1e20, 1e21]
        .serialize(&mut serializer)
        .unwrap();
    assert_eq!(
        String::from_utf8(bytes).unwrap(),
        "[0,1,0.000001,1e-7,100000000000000000000,1e+21]"
    );
}

#[test]
fn rejected_imports_do_not_stage_or_publish_anything() {
    let mut store = TimelineStore::new("s", 0.0, Config::default());
    for input in [
        request("", PLAN),
        request(&"x".repeat(129), PLAN),
        request("blank", &PLAN.replace("Plan", " ")),
        request(
            "damaged",
            &PLAN.replace("[]", r#"[{"id":"bad","title":"a","weight":0}]"#),
        ),
        request("oversize", &"界".repeat(CHECKPOINT_BYTES / 3 + 1)),
    ] {
        assert!(store.edit(input).is_err());
        assert!(store.records().is_empty());
        assert!(store.state().prepared_import.is_none());
    }
}

#[test]
fn retries_after_prepare_and_publication_are_idempotent_and_refuse_id_reuse() {
    let mut first = TimelineStore::new("s", 0.0, Config::default());
    let edit = request("original", PLAN);
    let result = first.edit(edit.clone()).unwrap();
    let UserEditResult::Import {
        tree,
        reused: false,
        ..
    } = result
    else {
        panic!("expected fresh import")
    };
    assert_eq!(first.records().len(), 2);
    let private = fold_record(
        &TimelineState::new("s", 0.0, 0, false),
        &first.records()[0].record,
    );
    assert!(private.view.trees.is_empty());
    let mut store = TimelineStore::recover(private, vec![], Config::default());
    assert!(matches!(
        store.edit(edit.clone()).unwrap(),
        UserEditResult::Import { reused: true, .. }
    ));
    assert_eq!(store.records().len(), 1);
    assert_eq!(store.records()[0].type_name, "plugin:timeline/import-ready");
    assert!(matches!(
        store.edit(edit.clone()).unwrap(),
        UserEditResult::Import { reused: true, .. }
    ));
    assert!(
        store
            .edit(request("original", &PLAN.replace("Plan", "Change")))
            .is_err()
    );
    assert_eq!(store.records().len(), 1);
    store
        .edit(UserEdit::Remove {
            session_id: "s".into(),
            tree,
            draft: None,
        })
        .unwrap();
    assert!(store.edit(edit).is_err());
    assert!(store.view().trees.is_empty());
}
