//! Keyless live-session fixture harness (Rust execution plane).
//!
//! Folds a timed oracle-derived v4 session fixture through the REAL Rust
//! projection crates — `dsh-session-session-stats` (unit u028c, port of
//! `packages/session/session-stats/src/projection.ts`) and
//! `dsh-llm-token-meter` (unit u090b usage projection) — then diffs the wire
//! views against the canonical `fixtures/bash-tool-turn.expected.json`
//! acceptance values shared with the cargo-independent Python verifier
//! (`tools/verify_fixture.py`). Both planes must agree exactly; a divergence
//! is a conversion-fidelity defect in one of the two implementations.
//!
//! Usage:
//!   cargo run --manifest-path rust/migration/validation/live-session-fixture-harness/Cargo.toml -- \
//!     fixtures/bash-tool-turn.session.v4.fixture.jsonl fixtures/bash-tool-turn.expected.json [--json]
//!
//! Paths are resolved relative to the harness directory. Exit status is
//! nonzero on any mismatch.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use dsh_core::events::EventEnvelope;
use dsh_llm_token_meter::units::u090b::{TokenMeterEvent, TokenUsageProjectionDefinition};
use dsh_session_session_stats::units::u028c::SessionStatsProjectionDefinition;
use serde_json::{Value, json};

fn harness_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn resolve(path: &str) -> PathBuf {
    let candidate = PathBuf::from(path);
    if candidate.is_absolute() {
        candidate
    } else {
        harness_dir().join(candidate)
    }
}

fn load_envelopes(fixture: &Path) -> Result<Vec<EventEnvelope>, String> {
    let text = fs::read_to_string(fixture).map_err(|error| format!("read {fixture:?}: {error}"))?;
    let mut envelopes = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let value: Value =
            serde_json::from_str(line).map_err(|error| format!("line {}: {error}", index + 1))?;
        if value.get("type").and_then(Value::as_str) == Some("session") {
            continue; // the v4 header record is not an event envelope
        }
        let envelope: EventEnvelope = serde_json::from_value(value)
            .map_err(|error| format!("line {}: envelope decode: {error}", index + 1))?;
        envelopes.push(envelope);
    }
    Ok(envelopes)
}

fn fold(envelopes: &[EventEnvelope]) -> (Value, Value, bool, bool) {
    let mut stats = SessionStatsProjectionDefinition::init();
    let mut usage = TokenUsageProjectionDefinition::init();
    let mut monotonic = true;
    let mut sequenced = true;
    let mut previous_time: Option<i64> = None;
    for (index, envelope) in envelopes.iter().enumerate() {
        if envelope.seq.get() != index as u64 {
            sequenced = false;
        }
        if let Some(previous) = previous_time
            && envelope.time < previous
        {
            monotonic = false;
        }
        previous_time = Some(envelope.time);
        stats = SessionStatsProjectionDefinition::apply_event(&stats, envelope);
        let meter_event = TokenMeterEvent {
            kind: envelope.kind.clone(),
            seq: envelope.seq,
            time: envelope.time,
            data: envelope.data.clone(),
            surface_op: envelope.surface_op.clone(),
            source_event_seqs: envelope.source_event_seqs.clone(),
            ignorable: envelope.ignorable,
        };
        usage = TokenUsageProjectionDefinition::apply(&usage, &meter_event);
    }
    let stats_view = SessionStatsProjectionDefinition::view(&stats);
    let usage_view = TokenUsageProjectionDefinition::view(&usage);
    (
        serde_json::to_value(stats_view).expect("stats view serializes"),
        serde_json::to_value(usage_view).expect("usage view serializes"),
        monotonic,
        sequenced,
    )
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let json_out = args.iter().any(|arg| arg == "--json");
    let positional: Vec<&str> = args
        .iter()
        .filter(|arg| !arg.starts_with("--"))
        .map(String::as_str)
        .collect();
    if positional.len() < 2 {
        eprintln!("usage: live-session-fixture-harness <fixture.jsonl> <expected.json> [--json]");
        return ExitCode::from(2);
    }
    let fixture_path = resolve(positional[0]);
    let expected_path = resolve(positional[1]);

    let envelopes = match load_envelopes(&fixture_path) {
        Ok(envelopes) => envelopes,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let expected_text = match fs::read_to_string(&expected_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("read {expected_path:?}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let expected: Value = match serde_json::from_str(&expected_text) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("parse {expected_path:?}: {error}");
            return ExitCode::FAILURE;
        }
    };

    let (stats_view, usage_view, monotonic, sequenced) = fold(&envelopes);

    let mut mismatches = Vec::new();
    let mut compare = |path: &str, actual: &Value, expected: Option<&Value>| {
        if Some(actual) != expected {
            mismatches.push(json!({
                "path": path,
                "expected": expected.cloned().unwrap_or(Value::Null),
                "actual": actual,
            }));
        }
    };
    compare("eventCount", &json!(envelopes.len()), expected.get("eventCount"));
    compare("monotonicEnvelopeTimes", &json!(monotonic), Some(&json!(true)));
    compare("contiguousSeqs", &json!(sequenced), Some(&json!(true)));
    compare("sessionStats", &stats_view, expected.get("sessionStats"));
    // The tokenUsage wire view uses camelCase in both planes.
    compare("tokenUsage", &usage_view, expected.get("tokenUsage"));

    let verdict = json!({
        "plane": "rust-real-crates",
        "fixture": positional[0],
        "expected": positional[1],
        "status": if mismatches.is_empty() { "pass" } else { "fail" },
        "mismatches": mismatches,
        "actual": {
            "sessionStats": stats_view,
            "tokenUsage": usage_view,
        },
    });
    let status = verdict["status"].as_str() == Some("pass");
    if json_out {
        println!("{}", serde_json::to_string_pretty(&verdict).expect("verdict serializes"));
    } else {
        println!(
            "{}",
            serde_json::to_string(&json!({
                "status": verdict["status"],
                "mismatches": verdict["mismatches"].as_array().map(Vec::len).unwrap_or(0),
                "sessionStats": verdict["actual"]["sessionStats"],
            }))
            .expect("summary serializes")
        );
    }
    if status { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
