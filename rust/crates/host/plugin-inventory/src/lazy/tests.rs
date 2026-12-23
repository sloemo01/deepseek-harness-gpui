use std::collections::BTreeSet;

use super::*;

const VALID_MINIMAL: &str = include_str!("fixtures/valid-minimal.json");
const INVALID_SCHEMA_VERSION: &str = include_str!("fixtures/invalid-schema-version.json");
const INVALID_DUPLICATE_SERVICE: &str = include_str!("fixtures/invalid-duplicate-service.json");
const INVALID_DUPLICATE_METHOD: &str = include_str!("fixtures/invalid-duplicate-method.json");
const INVALID_REPLAY_CONSTRAINTS: &str = include_str!("fixtures/invalid-replay-constraints.json");
const INVALID_UNPROJECTED: &str = include_str!("fixtures/invalid-unprojected.json");
const INVALID_INITIAL_POLICY: &str = include_str!("fixtures/invalid-initial-policy.json");
const INVALID_RUNTIME_ACTIVATION: &str = include_str!("fixtures/invalid-runtime-activation.json");

fn method<'a>(map: &'a LazyServiceMap, service: &str, name: &str) -> &'a MethodRule {
    map.services
        .iter()
        .find(|row| row.service == service)
        .unwrap_or_else(|| panic!("missing service {service}"))
        .methods
        .iter()
        .find(|row| row.method == name)
        .unwrap_or_else(|| panic!("missing method {service}.{name}"))
}

fn validation_issues(json: &str) -> Vec<ValidationIssue> {
    match parse_lazy_service_map(json) {
        Err(LazyServiceMapError::Validation(issues)) => issues,
        Err(error) => panic!("expected validation issues, got {error}"),
        Ok(_) => panic!("expected validation issues, got a valid map"),
    }
}

fn assert_issue(issues: &[ValidationIssue], path_part: &str, message_part: &str) {
    assert!(
        issues
            .iter()
            .any(|issue| issue.path.contains(path_part) && issue.message.contains(message_part)),
        "missing issue containing path {path_part:?} and message {message_part:?} in {issues:#?}"
    );
}

#[test]
fn embedded_proposal_is_valid_machine_readable_proposal_data() {
    let map = proposal_map().expect("embedded proposal validates");
    assert_eq!(map.schema_version, LAZY_SERVICE_MAP_SCHEMA_VERSION);
    assert_eq!(map.status, MapStatus::Proposal);
    assert_eq!(map.id, "dsh.lazy-service-map");
    assert_eq!(map.activation.mode, ActivationMode::ProposalOnly);
    assert!(!map.activation.runtime_integration);
    assert!(map.activation.do_not_use_for_runtime_decisions);
    assert_eq!(map.services.len(), 35);
    assert_eq!(
        map.services
            .iter()
            .map(|service| service.methods.len())
            .sum::<usize>(),
        253,
        "method coverage changes should be deliberate and reviewed"
    );

    let serialized = serde_json::to_string_pretty(&map).expect("serialize canonical map");
    let roundtrip = parse_lazy_service_map(&serialized).expect("serialized map validates");
    assert_eq!(roundtrip, map);
}

#[test]
fn pure_replayable_registrations_have_exact_initial_constraints() {
    let map = proposal_map().unwrap();
    let required: BTreeSet<_> = [
        ReplayRequirement::Global,
        ReplayRequirement::Unconditional,
        ReplayRequirement::NoWhen,
        ReplayRequirement::NoRoutingKey,
    ]
    .into_iter()
    .collect();

    for (service, name) in [("tools", "register"), ("commands", "register")] {
        let rule = method(&map, service, name);
        assert_eq!(
            rule.disposition,
            Disposition::Replayable,
            "{service}.{name}"
        );
        let replay = rule.replay.as_ref().expect("replay constraints");
        assert_eq!(replay.capture, ReplayCapture::Registration);
        assert_eq!(
            replay.on_constraint_violation,
            ConstraintViolationOutcome::Resident
        );
        assert_eq!(
            replay.requires.iter().copied().collect::<BTreeSet<_>>(),
            required,
            "{service}.{name}"
        );
    }

    let mut replayable = map
        .services
        .iter()
        .flat_map(|service| {
            service.methods.iter().filter_map(move |method| {
                (method.disposition == Disposition::Replayable)
                    .then(|| format!("{}.{}", service.service, method.method))
            })
        })
        .collect::<Vec<_>>();
    replayable.sort();
    assert_eq!(replayable, ["commands.register", "tools.register"]);
}

#[test]
fn resident_rules_cover_hooks_provide_inject_effects_and_subprocess() {
    let map = proposal_map().unwrap();
    for (service, name) in [
        ("ctx", "provide"),
        ("ctx", "inject"),
        ("ctx", "effect"),
        ("ctx", "on"),
        ("ctx", "once"),
        ("events", "on"),
        ("events", "once"),
        ("subprocess", "resolveExecutable"),
        ("subprocess", "spawn"),
        ("sessionProjections", "register"),
        ("sessionProjections", "onChanged"),
        ("systemPrompt", "onChanged"),
        ("agentPresets", "register"),
        ("authorization", "registerFlow"),
    ] {
        assert_eq!(
            method(&map, service, name).disposition,
            Disposition::Resident,
            "{service}.{name}"
        );
    }
}

#[test]
fn live_service_projections_are_resident_on_use() {
    let map = proposal_map().unwrap();
    for (service, names) in [
        (
            "agents",
            vec!["turnBoundaryOf", "list", "get", "currentInitiator"],
        ),
        ("sessions", vec!["flush", "get", "list"]),
        (
            "subagents",
            vec![
                "rootOf",
                "prompt",
                "startActivation",
                "list",
                "resolveMaxDepth",
            ],
        ),
        (
            "credentials",
            vec!["resolve", "set", "readRecord", "modifyRecord"],
        ),
        (
            "sessionPersistence",
            vec![
                "create",
                "open",
                "flush",
                "stat",
                "list",
                "handle.read",
                "handle.append",
            ],
        ),
    ] {
        for name in names {
            assert_eq!(
                method(&map, service, name).disposition,
                Disposition::ResidentOnUse,
                "{service}.{name}"
            );
        }
    }

    assert_eq!(
        method(&map, "agents", "agent.ctx.on").disposition,
        Disposition::Resident,
        "nested agent event hooks follow the stricter hook rule"
    );
}

#[test]
fn unprojected_services_are_unavailable_with_catch_all_rules() {
    let map = proposal_map().unwrap();
    for service in map
        .services
        .iter()
        .filter(|service| service.projection == Projection::Unprojected)
    {
        assert!(
            service.methods.iter().any(|method| method.method == "*"),
            "{} lacks catch-all",
            service.service
        );
        assert!(
            service
                .methods
                .iter()
                .all(|method| method.disposition == Disposition::Unavailable),
            "{} has a non-unavailable method",
            service.service
        );
    }
    assert_eq!(
        method(&map, "sessionController", "projections").disposition,
        Disposition::Unavailable
    );
    assert_eq!(
        method(&map, "fs", "writeText").disposition,
        Disposition::Unavailable
    );
    assert_eq!(
        method(&map, "authorization", "list").disposition,
        Disposition::Unavailable,
        "partial projections can also mark individual missing oracle methods"
    );
    assert_eq!(
        method(&map, "commands", "execute").disposition,
        Disposition::Unavailable,
        "the worker command projection is not an execution authority"
    );
}

#[test]
fn defaults_are_conservative_and_versioned_invalidation_inputs_are_present() {
    let map = proposal_map().unwrap();
    assert_eq!(map.defaults.unknown_service, Disposition::Unavailable);
    assert_eq!(map.defaults.unknown_method, Disposition::Resident);
    assert_eq!(
        map.defaults.observed_activation_escape,
        ActivationEscape::PromoteToResident
    );
    for required in [
        "plugin-version",
        "plugin-config",
        "loader-row",
        "dsh-version",
        "map-schema-version",
    ] {
        assert!(
            map.defaults
                .recording_invalidation
                .iter()
                .any(|input| input == required)
        );
    }
}

#[test]
fn valid_minimal_fixture_validates() {
    let map = parse_lazy_service_map(VALID_MINIMAL).expect("valid fixture");
    assert_eq!(map.schema_version, LAZY_SERVICE_MAP_SCHEMA_VERSION);
    assert_eq!(map.services.len(), 5);
}

#[test]
fn schema_version_is_validated_explicitly() {
    let issues = validation_issues(INVALID_SCHEMA_VERSION);
    assert_issue(&issues, "schemaVersion", "unsupported schema version 999");
}

#[test]
fn duplicate_services_and_methods_are_rejected() {
    let issues = validation_issues(INVALID_DUPLICATE_SERVICE);
    assert_issue(&issues, "services[5].service", "duplicate service rule");

    let issues = validation_issues(INVALID_DUPLICATE_METHOD);
    assert_issue(
        &issues,
        "services[1].methods[1].method",
        "duplicate method rule",
    );
}

#[test]
fn replayable_methods_must_carry_the_complete_pure_registration_constraints() {
    let issues = validation_issues(INVALID_REPLAY_CONSTRAINTS);
    assert_issue(
        &issues,
        "services[1].methods[0].replay.requires",
        "missing required pure-registration constraint",
    );
}

#[test]
fn unprojected_services_cannot_claim_live_use() {
    let issues = validation_issues(INVALID_UNPROJECTED);
    assert_issue(
        &issues,
        "services[4].methods[0].disposition",
        "must be unavailable",
    );
}

#[test]
fn initial_policy_rejects_resident_required_methods_marked_live_use() {
    let issues = validation_issues(INVALID_INITIAL_POLICY);
    assert_issue(
        &issues,
        "services.subprocess.spawn",
        "initial policy requires Resident",
    );
}

#[test]
fn proposal_cannot_be_marked_as_runtime_integrated() {
    let issues = validation_issues(INVALID_RUNTIME_ACTIVATION);
    assert_issue(&issues, "activation.runtimeIntegration", "must be false");
}

#[test]
fn schema_v1_rejects_unknown_fields_so_extensions_require_a_schema_revision() {
    let mut value: serde_json::Value = serde_json::from_str(VALID_MINIMAL).unwrap();
    value
        .as_object_mut()
        .unwrap()
        .insert("futureField".to_owned(), serde_json::Value::Bool(true));
    let error = parse_lazy_service_map(&serde_json::to_string(&value).unwrap()).unwrap_err();
    match error {
        LazyServiceMapError::Json(error) => {
            assert!(error.to_string().contains("unknown field"), "{error}");
        }
        other => panic!("expected strict-schema JSON error, got {other}"),
    }
}
