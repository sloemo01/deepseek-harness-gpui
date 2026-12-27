//! Session wire vocabulary and independent evidence of worker-side dispatch.
//! A dispatch site is not proof of reachability, payload fidelity or dispatch
//! mode. Catalog names and modes are checked separately by `oracle::declared`.
use std::{collections::BTreeSet, fs, path::Path};

pub(super) fn observe(rust: &Path, original: &BTreeSet<String>) -> BTreeSet<String> {
    let read = |file: &str| {
        fs::read_to_string(rust.join(file)).unwrap_or_else(|error| panic!("{file}: {error}"))
    };
    let mut rows = session_events(&read("crates/core/src/events.rs"));
    let worker = read("crates/cordis/src/js_bridge/node_worker.rs");
    // Exclude the worker's Rust test module and its example plugin scripts.
    let script = between(&worker, "const WORKER_SCRIPT: &str = concat!(", "\n\"#);");
    let hooks = read("crates/api/session-controller/src/units/u002/js_hooks.rs");
    let mut producers = dispatches(script, &hooks);
    // Part of the same script, in a file of its own.
    assert!(script.contains("include_str!(\"host_hooks.js\")"));
    producers.extend(literal_dispatches(&read("crates/cordis/src/js_bridge/host_hooks.js")));
    for name in original
        .iter()
        .filter_map(|r| r.strip_prefix("host/event/"))
    {
        if producers.contains(name) {
            rows.insert(format!("runtime/event/{name}"));
        }
    }
    rows
}

fn between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    source
        .split_once(start)
        .unwrap_or_else(|| panic!("missing {start}"))
        .1
        .split_once(end)
        .unwrap_or_else(|| panic!("missing {end} after {start}"))
        .0
}

fn session_events(source: &str) -> BTreeSet<String> {
    let body = between(
        source,
        "pub const KNOWN_SESSION_EVENT_TYPES: &[&str] = &[",
        "];",
    );
    // The native lookup is a binary search. The right set in the wrong order
    // can still make a required wire event unreadable.
    let mut rows = BTreeSet::new();
    for line in body.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let name: String = serde_json::from_str(line.trim_end_matches(','))
            .unwrap_or_else(|_| panic!("invalid session event: {line}"));
        let row = format!("session/event/{name}");
        assert!(
            rows.last().is_none_or(|prev| prev < &row),
            "duplicate or out-of-order session event: {name}"
        );
        rows.insert(row);
    }
    assert!(!rows.is_empty(), "missing session event vocabulary");
    rows
}

// Recognize single-line production call forms in resolveEventDispatch: literal
// name, or a known receiver followed by a literal name. Do not count listener
// registration, a catalog entry, or HOST_EVENTS alone as dispatch evidence.
fn literal_dispatches(script: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let announces = script.contains(
        "const announce = (name, value) => void workerEvents.parallel(null, name, value)",
    );
    for line in script.lines() {
        let code = line.split_once("//").map_or(line, |(code, _)| code).trim();
        if code.starts_with(['*', '/']) {
            continue;
        }
        if announces
            && let Some((_, call)) = code.split_once(" announce('")
            && let Some((name, _)) = call.split_once("',")
        {
            names.insert(name.to_owned());
        }
        for call in code.split("workerEvents.").skip(1) {
            let Some(("emit" | "serial" | "parallel" | "waterfall" | "bail", args)) =
                call.split_once('(')
            else {
                continue;
            };
            let Some((first, rest)) = args.split_once(',') else {
                continue;
            };
            let arg = match first.trim() {
                "null" | "{}" | "agentEventReceiver(agent)" | "hookReceiver(exec)" | "sessionEventReceiver(session)" | "sessionEventReceiver(agent.session)" => {
                    rest.trim_start()
                }
                other => other,
            };
            if let Some((name, _)) = arg.strip_prefix('\'').and_then(|s| s.split_once('\'')) {
                names.insert(name.to_owned());
            }
        }
    }
    names
}

fn dispatches(script: &str, hooks: &str) -> BTreeSet<String> {
    let mut names = literal_dispatches(script);
    // Agent notifications travel through a generic queue. Require both the
    // Rust send and the corresponding JS listener filter and dispatcher.
    let listened = between(script, "const HOST_EVENTS = new Set([", "]);");
    if hooks.contains("bridge.push_event(\"host/event\", args)")
        && script.contains("deliverHostEvent(event.args)")
        && script.contains("workerEvents.parallel(receiver, name, ...payload)")
    {
        for line in hooks
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
        {
            if let Some((_, call)) = line.split_once(".send(\"")
                && let Some((name, _)) = call.split_once("\", ||")
                && listened.contains(&format!("'{name}'"))
            {
                names.insert(name.to_owned());
            }
        }
    }
    // Request errors use the generic waterfall fallback. Named overrides
    // (such as turn-stopping) must have their own literal dispatch above.
    if hooks.contains("bridge.invoke_waterfall(&id, name,")
        && script.contains("workerEvents.waterfall(agentEventReceiver(agent), name,")
    {
        for line in hooks.lines().filter_map(|line| line.strip_prefix("const ")) {
            if let Some((id, value)) = line.split_once(": &str = \"")
                && let Some(name) = value.strip_suffix("\";")
                && hooks.contains(&format!(".run({id},"))
                && listened.contains(&format!("'{name}'"))
                && !script.contains(&format!("async '{name}'("))
            {
                names.insert(name.to_owned());
            }
        }
    }
    names
}

#[test]
fn registrations_and_host_filters_are_not_producers() {
    let script = "const HOST_EVENTS = new Set(['queued', 'unused']);
        registerEventListener('not-produced', listener);
        // workerEvents.emit('comment', payload);
        workerEvents.parallel(receiver, name, ...payload);
        deliverHostEvent(event.args);
        workerEvents.emit('direct', value);
        workerEvents.serial(agentEventReceiver(agent), 'scoped', payload);";
    let hooks = "bridge.push_event(\"host/event\", args);\nstatus.send(\"queued\", || value);";
    assert_eq!(
        dispatches(script, hooks),
        BTreeSet::from(["direct".into(), "queued".into(), "scoped".into()])
    );
    assert!(!dispatches(script, "").contains("queued"));
}
