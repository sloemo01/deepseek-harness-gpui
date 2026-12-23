use super::*;

fn activation(id: &str) -> JsActivation {
    serde_json::from_value(json!({
        "activation_id": id, "resolved_name": "fixture", "declared_inject": ["one"],
        "provided_services": {"fixture": {"payload": "value".repeat(1024)}},
        "effect_count": 1, "logs": [{"level": "Info", "message": "started"}],
        "listener_records": [{"event": "ready", "ordinal": 1, "contextKind": "root"}],
        "command_captures": [{"callbackId": "old", "name": "echo", "description": "Echo"}],
        "capture_order": [{"kind": "command", "name": "echo", "sequence": 1}],
        "guard_verdict": {"resident": true, "violations": ["timer"]}
    })).unwrap()
}

fn entry(active: &JsActivation, params: &str) -> JournalEntry {
    JournalEntry {
        activation_id: active.activation_id.clone(),
        row: active.activation_id.clone(),
        specifier: "fixture".into(),
        params: params.into(),
        activation: active.clone(),
    }
}

#[test]
fn activation_journal_preserves_registration_checks_and_guard_not_host_payloads() {
    let original = activation("first");
    let mut journal = ActivationJournal::default();
    journal.push(entry(&original, "{}"));
    let row = (&journal).into_iter().next().unwrap();
    assert_eq!(&*row.params, "{}");
    assert_eq!(row.activation.guard_verdict, original.guard_verdict);
    assert!(row.activation.logs.is_empty() && row.activation.listener_records.is_empty());
    assert!(row.activation.provided_services["fixture"].is_null());
    assert_eq!(original, activation("first"));

    let mut replay = original.clone();
    replay.command_captures[0].callback_id = "new".into();
    let mut forward = HashMap::new();
    map_replayed_activation(row.activation, &replay, &mut forward).unwrap();
    assert_eq!(forward["old"], "new");
    forward.clear();
    replay.provided_services.clear();
    assert!(map_replayed_activation(row.activation, &replay, &mut forward).is_err());
    assert!(forward.is_empty());
    replay.provided_services = original.provided_services;
    replay.capture_order[0].sequence += 1;
    assert!(map_replayed_activation(row.activation, &replay, &mut forward).is_err());
    assert!(forward.is_empty());
}

#[test]
fn activation_journal_shares_exact_scope_fragments_and_releases_snapshots() {
    let request = |id: &str| json!({
        "id": id, "config": {"label": id, "nested": {"scope": {"label": "β"}}},
        "scope": {
            "env": {"LANG": "中文".repeat(512)}, "cwd": id,
            "services": {"example": {"row": id, "state": "π".repeat(512)}},
            "serviceNames": ["example".repeat(512)]
        },
        "specifier": id
    }).to_string();
    let requests = [request("一"), request("二")];
    let mut state = IdleState::default();
    state.journal.push(entry(&activation("一"), &requests[0]));
    state.journal.push(entry(&activation("二"), &requests[1]));
    let snapshot = state.journal.clone();
    assert!(Arc::ptr_eq(&snapshot.0[0], &state.journal.0[0]));
    let first = Arc::downgrade(&snapshot.0[0]);
    let shared = snapshot.0[0].params.iter().find(|part| part.contains("中文")).unwrap();
    assert!(snapshot.0[1].params.iter().any(|part| Arc::ptr_eq(part, shared)));
    let shared = Arc::downgrade(shared);
    state.journal.retain(|entry| entry.activation_id != "一");
    assert_eq!(state.journal.len(), 1);
    for (row, expected) in (&snapshot).into_iter().zip(&requests) {
        assert!(row.params.1.get().is_none());
        assert_eq!(&*row.params, expected.as_str());
    }
    drop(snapshot);
    assert!(first.upgrade().is_none());
    assert!(shared.upgrade().is_some());
    assert_eq!(&*(&state.journal).into_iter().next().unwrap().params, requests[1]);
    state.forget_run();
    assert!(shared.upgrade().is_none());
}
