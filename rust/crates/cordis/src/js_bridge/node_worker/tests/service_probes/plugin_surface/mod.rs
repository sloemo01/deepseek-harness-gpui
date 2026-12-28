//! Offline rc.4 plugin contract gate. See README.md for evidence limits.

mod events;
mod oracle;
mod remotes;
mod routes;
mod worker;

use sha2::{Digest, Sha256};

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

type Rows = BTreeSet<String>;
const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/js_bridge/node_worker/tests/service_probes/plugin_surface"
);
const ORACLE_SHA256: &str = "4133947dc5bfedc9df9fa942f1a29c5d0d429c25e830e8f97fd24c29d772a517";
const ROUTES_SHA256: &str = "6e50dc547983e26459f4d23fdfe2ac22d855a23f06aba24c14e462ceb6625390";

fn parse(text: &str) -> Rows {
    let mut rows = Rows::new();
    for line in text.lines() {
        assert!(
            !line.is_empty() && line.trim() == line && !line.contains(char::is_control),
            "empty or malformed contract row: {line:?}"
        );
        assert!(
            rows.last().is_none_or(|p: &String| p.as_str() < line),
            "duplicate or unsorted contract row: {line}"
        );
        rows.insert(line.to_owned());
    }
    rows
}

fn fixture(name: &str) -> String {
    let path = Path::new(FIXTURES).join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

// Even an otherwise valid, sorted subset must not silently lower the offline bar.
fn snapshot(text: &str, digest: &str) -> Rows {
    let normalized = text.replace("\r\n", "\n");
    assert_eq!(
        format!("{:x}", Sha256::digest(normalized.as_bytes())),
        digest,
        "rc.4 snapshot changed; compare with original packages before refreshing the pin"
    );
    parse(&normalized)
}

fn diff(a: &Rows, b: &Rows) -> String {
    a.difference(b).cloned().collect::<Vec<_>>().join("\n")
}

fn check_stage(pinned: &Rows, extracted: &Rows) {
    assert!(
        pinned == extracted,
        "rc.4 packages differ from the pinned contract. Review the source before updating fixtures.\nAdded in packages:\n{}\nAbsent from packages:\n{}",
        diff(extracted, pinned),
        diff(pinned, extracted)
    );
}

fn original() -> Rows {
    let mut pinned = snapshot(&fixture("oracle.txt"), ORACLE_SHA256);
    let routes = snapshot(&fixture("routes.txt"), ROUTES_SHA256);
    assert!(routes.iter().all(|r| r.starts_with("route/")) && !routes.is_empty());
    assert!(pinned.is_disjoint(&routes));
    pinned.extend(routes);
    for prefix in [
        "host/service/",
        "host/member/",
        "host/remote/",
        "host/event/",
        "host/mode/",
        "client/service/",
        "client/member/",
        "client/event/",
        "client/mode/",
        "session/event/",
    ] {
        assert!(
            pinned.iter().any(|r| r.starts_with(prefix)),
            "missing contract family {prefix}"
        );
    }
    if let Some(path) = env::var_os("DSH_RC4_STAGE") {
        assert!(!path.is_empty(), "DSH_RC4_STAGE requires a stage root");
        let stage = PathBuf::from(path)
            .canonicalize()
            .expect("invalid DSH_RC4_STAGE");
        for package in [
            "dsh-cordis-host-runner",
            "dsh-cordis-client-runner",
            "dsh-session",
        ] {
            let source = oracle::staged(&stage, &format!("{package}/package.json"));
            let metadata: serde_json::Value = serde_json::from_str(&source).unwrap();
            assert_eq!(metadata["name"], format!("@deepseek-ai/{package}"));
            assert_eq!(
                metadata["version"], "0.3.0-rc.4",
                "wrong stage for {package}"
            );
        }
        let mut extracted = oracle::extract(&stage);
        extracted.extend(routes::original(&stage));
        check_stage(&pinned, &extracted);
    }
    pinned
}

// Published metadata and implementation evidence are independent obligations. A
// missing catalog row never exempts a still-projected worker method, or vice versa.
fn expected(original: &Rows) -> Rows {
    let mut rows = original.clone();
    for row in original {
        if let Some(host) = row.strip_prefix("host/") {
            if !host.starts_with("mode/") {
                rows.insert(format!("runtime/{host}"));
            }
        } else {
            assert!(
                row.starts_with("client/")
                    || row.starts_with("session/event/")
                    || row.starts_with("route/"),
                "unrecognized original contract row: {row}"
            );
        }
    }
    rows
}

fn missing() -> Rows {
    let rust = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let original = original();
    let mut observed = oracle::declared(&rust);
    observed.extend(worker::observe(&rust, &original));
    observed.extend(events::observe(&rust, &original));
    observed.extend(remotes::observe(&rust, &original));
    observed.extend(routes::native(&rust));
    expected(&original).difference(&observed).cloned().collect()
}

fn enforce(gaps: &Rows, reviewed: &Rows, strict: bool) -> Result<(), String> {
    if strict && !gaps.is_empty() {
        return Err(format!(
            "{} rc.4 gaps (strict mode):\n{}",
            gaps.len(),
            diff(gaps, &Rows::new())
        ));
    }
    if gaps != reviewed {
        return Err(format!(
            "New rc.4 gaps (restore coverage):\n{}\nStale exceptions (remove from known-gaps.txt):\n{}",
            diff(gaps, reviewed),
            diff(reviewed, gaps)
        ));
    }
    Ok(())
}

#[test]
fn plugin_surface_matches_rc4() {
    let strict = match env::var("DSH_PARITY_STRICT") {
        Ok(value) if value == "1" => true,
        Ok(value) if value == "0" => false,
        Err(env::VarError::NotPresent) => false,
        _ => panic!("DSH_PARITY_STRICT must be 0 or 1"),
    };
    let gaps = missing();
    let reviewed = parse(&fixture("known-gaps.txt"));
    enforce(&gaps, &reviewed, strict).unwrap_or_else(|message| panic!("{message}"));
    eprintln!(
        "{} reviewed rc.4 gaps (known-gaps.txt):\n{}",
        gaps.len(),
        diff(&gaps, &Rows::new())
    );
}

/// Print evidence only. This path never reads or updates the exception list.
#[test]
#[ignore = "manual diagnostic; redirect stdout outside the checkout and review"]
fn capture_plugin_surface_gaps() {
    let gaps = missing();
    println!("BEGIN_PLUGIN_SURFACE_GAPS");
    for row in gaps {
        println!("{row}");
    }
    println!("END_PLUGIN_SURFACE_GAPS");
}

#[test]
fn losing_a_projection_fails_even_if_the_declaration_is_already_missing() {
    let original = parse(
        "client/service/ui\nhost/event/update\nhost/member/example/get\nhost/remote/example/fetch\nhost/service/example\nroute/GET /sample\nsession/event/change\n",
    );
    let required = expected(&original);
    let reviewed = parse("host/member/example/get\n");
    let mut observed: Rows = required.difference(&reviewed).cloned().collect();
    assert!(enforce(&reviewed, &reviewed, false).is_ok());
    assert!(enforce(&reviewed, &reviewed, true).is_err());
    assert!(enforce(&Rows::new(), &reviewed, false).is_err());
    for loss in [
        "runtime/member/example/get",
        "runtime/service/example",
        "runtime/event/update",
        "runtime/remote/example/fetch",
        "session/event/change",
        "client/service/ui",
        "route/GET /sample",
    ] {
        assert!(observed.remove(loss));
        let gaps = required.difference(&observed).cloned().collect();
        assert!(enforce(&gaps, &reviewed, false).unwrap_err().contains(loss));
        observed.insert(loss.to_owned());
    }
    // Even with perfect metadata and no historic debt, losing a single method fails.
    observed.extend(reviewed);
    assert!(observed.remove("runtime/member/example/get"));
    assert!(observed.contains("host/member/example/get"));
    let gaps = required.difference(&observed).cloned().collect();
    assert!(enforce(&gaps, &Rows::new(), false).is_err());
}

#[test]
fn rejects_corrupt_or_outdated_contracts() {
    for malformed in ["a\na", "b\na", "a\n\nb", " a"] {
        assert!(std::panic::catch_unwind(|| parse(malformed)).is_err());
    }
    let text = "host/service/a\nhost/service/b\n";
    let digest = format!("{:x}", Sha256::digest(text.as_bytes()));
    assert!(std::panic::catch_unwind(|| snapshot("host/service/a\n", &digest)).is_err());
    let pinned = parse("host/service/a");
    let added = parse("host/service/a\nhost/service/b");
    assert!(std::panic::catch_unwind(|| check_stage(&pinned, &added)).is_err());
    assert!(std::panic::catch_unwind(|| check_stage(&added, &pinned)).is_err());
}
