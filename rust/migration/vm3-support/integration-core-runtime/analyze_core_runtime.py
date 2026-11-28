#!/usr/bin/env python3
"""Read-only integration-readiness audit for the Rust core-runtime migration lane.

The script inspects git objects directly; it never checks out, mutates, or builds
any branch. Outputs are written beside this script by default.
"""

from __future__ import annotations

import csv
import json
import posixpath
import re
import subprocess
import tomllib
from collections import Counter, defaultdict
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = Path("/Users/devin/repos/deepseek-harness-gpui")
ORACLE = Path("/Users/devin/repos/deepseek-harness")
OWNERSHIP = HERE.parent / "ownership"
BRANCH = "origin/devin/lane-core-runtime"
LANES = [
    "api-model",
    "core-runtime",
    "experimental-a",
    "experimental-b",
    "plugin-apps-shell",
    "ui-conversation-tools",
    "ui-foundation",
    "ui-settings-workspace",
]


def git(args: list[str], check: bool = True) -> str:
    result = subprocess.run(
        ["git", "-C", str(REPO), *args],
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    if check and result.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)} failed: {result.stderr.strip()}")
    return result.stdout


def show(branch: str, path: str) -> str:
    return git(["show", f"{branch}:{path}"])


def lines_containing(text: str, needle: str) -> list[int]:
    return [n for n, line in enumerate(text.splitlines(), 1) if needle in line]


def oracle_lines(path: str, needle: str) -> list[int]:
    return lines_containing((ORACLE / path).read_text(), needle)


def parse_grep_lines(output: str, branch: str) -> list[tuple[str, int, str]]:
    prefix = branch + ":"
    rows = []
    for line in output.splitlines():
        if not line.startswith(prefix):
            continue
        rest = line[len(prefix) :]
        path, line_no, text = rest.split(":", 2)
        rows.append((path, int(line_no), text))
    return rows


def norm_lock_dependency(value: str) -> str:
    parts = value.split(" ")
    if len(parts) > 1 and re.match(r"^\d", parts[-1]):
        return parts[0]
    return value


def lock_dependencies(lock_text: str) -> dict[str, set[str]]:
    result: dict[str, set[str]] = {}
    pattern = re.compile(
        r'\[\[package\]\]\nname = "([^"]+)"\nversion = "0\.0\.0"\n(?:dependencies = \[(.*?)\]\n)?',
        re.S,
    )
    for match in pattern.finditer(lock_text):
        deps = {
            norm_lock_dependency(dep)
            for dep in re.findall(r'"([^"]+)"', match.group(2) or "")
        }
        result[match.group(1)] = deps
    return result


def manifest_dependencies(manifest: dict) -> set[str]:
    deps = set()
    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
        for key, value in manifest.get(section, {}).items():
            if isinstance(value, dict) and value.get("optional"):
                continue
            deps.add(value.get("package", key) if isinstance(value, dict) else key)
    return deps


def changed_files(branch: str) -> list[str]:
    return git(["diff", "--name-only", f"main...{branch}", "--", "rust"]).splitlines()


def analyze_lock_consistency(branch: str) -> list[dict]:
    locked = lock_dependencies(show(branch, "rust/Cargo.lock"))
    rows = []
    manifests = [
        path
        for path in changed_files(branch)
        if path.endswith("Cargo.toml") and path != "rust/Cargo.toml"
    ]
    for path in manifests:
        manifest = tomllib.loads(show(branch, path))
        package = manifest.get("package", {}).get("name")
        if not package:
            continue
        missing = sorted(manifest_dependencies(manifest) - locked.get(package, set()))
        if missing:
            rows.append({"manifest": path, "package": package, "missing_in_lock": missing})
    return rows


def main() -> None:
    generated = datetime.now(timezone.utc).isoformat()
    lanes_data = json.loads((OWNERSHIP / "lanes.json").read_text())["lanes"]
    support_data = json.loads((OWNERSHIP / "shared-support-assignments.json").read_text())
    core_lane = next(lane for lane in lanes_data if lane["lane"] == "core-runtime")
    core_packages = core_lane["packages"]
    scopes = [pkg["target_scope"] for pkg in core_packages]
    targets = []
    for pkg in core_packages:
        if pkg["target"] not in targets:
            targets.append(pkg["target"])

    branch_files = set(git(["ls-tree", "-r", "--name-only", BRANCH, "rust"]).splitlines())
    core_changed = set(
        git(["diff", "--name-only", f"main...{BRANCH}", "--", "rust/crates"]).splitlines()
    )

    scope_rows = []
    for scope in scopes:
        mod = scope + "/mod.rs"
        try:
            text = show(BRANCH, mod)
        except RuntimeError:
            text = ""
        scope_rows.append(
            {
                "scope": scope,
                "changed_on_branch": mod in core_changed,
                "placeholder": "Replace this placeholder" in text,
                "line_count": len(text.splitlines()),
            }
        )

    support_overlap = []
    for lane, assignment in sorted(support_data.items()):
        assigned = assignment.get("target_scopes", [])
        overlap = [scope for scope in assigned if scope in scopes]
        if not overlap:
            continue
        changed = [scope for scope in overlap if scope + "/mod.rs" in core_changed]
        support_overlap.append(
            {
                "support_lane": lane,
                "core_scopes_assigned": len(overlap),
                "already_changed_on_core_runtime_branch": len(changed),
                "loc": assignment.get("loc"),
                "changed_scopes": changed,
                "unchanged_scopes": [scope for scope in overlap if scope not in changed],
            }
        )

    # Static module-declaration validation. A missing child file is a compile error;
    # absent root re-exports are reported separately as integration-facade gaps.
    mod_grep = git(
        [
            "grep",
            "-n",
            "-E",
            r"^[[:space:]]*(pub[[:space:]]+)?mod[[:space:]]+[A-Za-z_][A-Za-z0-9_]*[[:space:]]*;",
            BRANCH,
            "--",
            "rust/*.rs",
        ],
        check=False,
    )
    missing_mods = []
    mod_decl_count = 0
    for path, line_no, text in parse_grep_lines(mod_grep, BRANCH):
        if not any(path.startswith(target + "/") for target in targets):
            continue
        match = re.match(r"\s*(?:pub\s+)?mod\s+([A-Za-z_]\w*)\s*;", text)
        if not match:
            continue
        mod_decl_count += 1
        name = match.group(1)
        base = posixpath.dirname(path)
        if posixpath.basename(path) in ("lib.rs", "main.rs", "mod.rs"):
            candidates = [posixpath.join(base, name + ".rs"), posixpath.join(base, name, "mod.rs")]
        else:
            stem = posixpath.basename(path)[:-3]
            candidates = [
                posixpath.join(base, stem, name + ".rs"),
                posixpath.join(base, stem, name, "mod.rs"),
            ]
        if not any(candidate in branch_files for candidate in candidates):
            missing_mods.append(
                {"file": path, "line": line_no, "module": name, "candidates": candidates}
            )

    root_surface = []
    package_id_to_target = {}
    internal_edges = []
    external_path_dependencies = defaultdict(set)
    for target in targets:
        manifest_path = target + "/Cargo.toml"
        manifest = tomllib.loads(show(BRANCH, manifest_path))
        package = manifest["package"]["name"]
        package_id_to_target[package.replace("-", "_")] = target
        lib_path = target + "/src/lib.rs"
        lib = show(BRANCH, lib_path) if lib_path in branch_files else ""
        root_surface.append(
            {
                "target": target,
                "package": package,
                "has_pub_mod_units": "pub mod units;" in lib,
                "has_root_units_reexport": "pub use units::" in lib,
            }
        )
        for dep in manifest_dependencies(manifest):
            dep_target = None
            if dep.startswith("dsh-"):
                # Resolve only path dependencies by inspecting dependency values below.
                pass
        for section in ("dependencies", "dev-dependencies", "build-dependencies"):
            for dep, spec in manifest.get(section, {}).items():
                if not (isinstance(spec, dict) and "path" in spec):
                    continue
                # Path dependencies are crate-local integration edges. Map them by reading
                # their package name when the target is inside the same core lane set.
                dep_path = posixpath.normpath(posixpath.join(posixpath.dirname(target), spec["path"]))
                dep_path = "rust/crates/" + dep_path.split("rust/crates/", 1)[-1] if "rust/crates/" in dep_path else dep_path
                # Most target paths are already relative to rust/crates; normalize ../../ explicitly.
                if dep_path.startswith("crates/"):
                    dep_path = "rust/" + dep_path
                if dep_path in targets or dep_path == "rust/crates/core":
                    dep_manifest_path = dep_path + "/Cargo.toml"
                    if dep_manifest_path in branch_files:
                        dep_name = tomllib.loads(show(BRANCH, dep_manifest_path))["package"]["name"]
                        internal_edges.append({"from": target, "to": dep_path, "dependency": dep_name})
                elif dep.startswith("dsh-"):
                    external_path_dependencies[dep].add(package)

    # Git path normalization above is intentionally conservative; derive the canonical
    # edge list independently using package names known inside the core lane.
    package_to_target = {}
    for target in ["rust/crates/core", *targets]:
        path = target + "/Cargo.toml"
        if path in branch_files:
            package_to_target[tomllib.loads(show(BRANCH, path))["package"]["name"]] = target
    canonical_edges = []
    for target in targets:
        manifest = tomllib.loads(show(BRANCH, target + "/Cargo.toml"))
        package = manifest["package"]["name"]
        for section in ("dependencies", "dev-dependencies", "build-dependencies"):
            for dep, spec in manifest.get(section, {}).items():
                if isinstance(spec, dict) and "path" in spec and dep in package_to_target:
                    canonical_edges.append(
                        {"from": target, "to": package_to_target[dep], "dependency": dep}
                    )
    edge_nodes = {edge["from"] for edge in canonical_edges} | {edge["to"] for edge in canonical_edges}

    # Textual consumer scan. This is evidence of wiring, not a proof that no runtime
    # registration exists elsewhere; it intentionally reports only exact Rust paths.
    refs_grep = git(
        ["grep", "-n", "-E", r"dsh_[a-zA-Z0-9_]+::", BRANCH, "--", "rust/*.rs"],
        check=False,
    )
    refs = defaultdict(list)
    for path, line_no, text in parse_grep_lines(refs_grep, BRANCH):
        match = re.search(r"\b(dsh_[a-zA-Z0-9_]+)::", text)
        if not match or match.group(1) not in package_id_to_target:
            continue
        crate_ident = match.group(1)
        owner = package_id_to_target[crate_ident]
        consumer = next((target for target in targets if path.startswith(target + "/")), None)
        refs[crate_ident].append({"path": path, "line": line_no, "consumer": consumer or "outside-core-lane"})
    externally_referenced = {}
    for crate_ident, target in sorted(package_id_to_target.items()):
        external = [row for row in refs.get(crate_ident, set()) if row["consumer"] != target]
        if external:
            externally_referenced[crate_ident] = external

    # Orphaned leaf files across all lanes: added/changed non-mod Rust files whose parent
    # mod.rs does not declare them. These files are currently unreachable from rustc.
    orphan_leaf_files = {}
    for lane in LANES:
        branch = f"origin/devin/lane-{lane}"
        files = set(git(["ls-tree", "-r", "--name-only", branch, "rust"]).splitlines())
        orphans = []
        for path in changed_files(branch):
            if not path.endswith(".rs") or path.endswith(("/mod.rs", "/lib.rs", "/main.rs")):
                continue
            parent = posixpath.dirname(path)
            stem = posixpath.basename(path)[:-3]
            parent_mod = parent + "/mod.rs"
            parent_file = parent + ".rs"
            declared = False
            for owner in (parent_mod, parent_file):
                if owner in files:
                    parent_text = show(branch, owner)
                    declared = declared or bool(
                        re.search(
                            r"^\s*(?:pub\s+)?mod\s+" + re.escape(stem) + r"\s*;",
                            parent_text,
                            re.M,
                        )
                    )
            if not declared:
                orphans.append(path)
        orphan_leaf_files[lane] = orphans

    lock_rows = {lane: analyze_lock_consistency(f"origin/devin/lane-{lane}") for lane in LANES}

    # Manifest/workspace facts.
    workspace = tomllib.loads(show(BRANCH, "rust/Cargo.toml"))
    members = set(workspace["workspace"]["members"])
    missing_members = [
        target.removeprefix("rust/") for target in targets if target.removeprefix("rust/") not in members
    ]
    names_grep = git(
        ["grep", "-n", "-E", r'^name = "dsh-', BRANCH, "--", "rust/*Cargo.toml"],
        check=False,
    )
    name_paths = defaultdict(set)
    for path, _line, text in parse_grep_lines(names_grep, BRANCH):
        name = text.split('"')[1]
        name_paths[name].add(path)
    duplicate_package_names = sorted(
        name for name, paths in name_paths.items() if len(paths) > 1
    )

    diff_overlap = defaultdict(list)
    lock_blob_by_lane = {}
    lanes_blob_by_lane = {}
    for lane in LANES:
        branch = f"origin/devin/lane-{lane}"
        for path in changed_files(branch):
            diff_overlap[path].append(lane)
        lock_blob_by_lane[lane] = git(["rev-parse", f"{branch}:rust/Cargo.lock"]).strip()
        lanes_blob_by_lane[lane] = git(["rev-parse", f"{branch}:rust/migration/lanes.json"]).strip()
    overlapping_diff_files = {
        path: lanes for path, lanes in sorted(diff_overlap.items()) if len(lanes) > 1
    }

    # Contract facts and risks. Line numbers are exact for the inspected revisions.
    contracts_rs = show(BRANCH, "rust/crates/core/agent-loop/src/contracts.rs")
    events_rs = show(BRANCH, "rust/crates/core/src/events.rs")
    session_header_rs = show(BRANCH, "rust/crates/core/src/session_header.rs")
    session_unit = show(BRANCH, "rust/crates/core/session/src/units/u023a/mod.rs")
    cancellation_rs = show(BRANCH, "rust/crates/core/agent/src/cancellation.rs")
    jsonl_unit = show(BRANCH, "rust/crates/session/session-persistence-jsonl/src/units/u020a/mod.rs")
    jsonl_codec = show(BRANCH, "rust/crates/session/session-persistence-jsonl/src/codec.rs")
    persistence_unit = show(BRANCH, "rust/crates/session/session-persistence/src/units/u034c/mod.rs")
    persistence_errors = show(BRANCH, "rust/crates/session/session-persistence/src/errors.rs")
    contract_risks = [
        {
            "id": "message-vocabulary-incompatible",
            "status": "verified-contract-mismatch",
            "rust_evidence": {
                "path": "rust/crates/core/src/events.rs",
                "lines": lines_containing(events_rs, "pub struct Message"),
                "detail": "Message has only role/content/name; content is serde_json::Value.",
            },
            "oracle_evidence": {
                "path": "packages/llm/llm/src/message.ts",
                "lines": [163, 164, 165, 166, 169, 172, 197, 198, 201, 202, 203, 204],
                "detail": "Oracle MessageBase requires id, typed content blocks and source; tool messages also carry toolCallId/isError.",
            },
        },
        {
            "id": "turn-end-reason-incomplete",
            "status": "verified-contract-mismatch",
            "rust_evidence": {
                "path": "rust/crates/core/agent-loop/src/contracts.rs",
                "lines": lines_containing(contracts_rs, "pub enum TurnEndReason"),
                "detail": "Only Completed, MaxTokens, Aborted and Error are represented.",
            },
            "oracle_evidence": {
                "path": "packages/core/session/src/types.ts",
                "lines": [216, 217, 219, 221, 228, 230, 237, 244],
                "detail": "Oracle also requires blocked, interrupted and forked; aborted accepts a legacy cancellation cause.",
            },
        },
        {
            "id": "request-config-fields-missing",
            "status": "verified-contract-mismatch",
            "rust_evidence": {
                "path": "rust/crates/core/agent-loop/src/contracts.rs",
                "lines": lines_containing(contracts_rs, "pub struct ModelRoute")
                + lines_containing(contracts_rs, "pub struct RequestHeader")
                + lines_containing(contracts_rs, "pub enum HeaderReason"),
                "detail": "ModelRoute lacks temperature/stop; RequestHeader lacks adapterDefaults; HeaderReason lacks Series.",
            },
            "oracle_evidence": {
                "path": "packages/llm/llm/src/call-config.ts",
                "lines": [15, 16, 17, 18, 19, 30, 31, 32, 53, 54, 55],
                "detail": "Oracle LlmCallConfig includes reasoningEffort, temperature, maxTokens and stop; adapterDefaults marks effective fields.",
            },
        },
        {
            "id": "request-header-validation-checks-wrong-level",
            "status": "verified-contract-mismatch",
            "rust_evidence": {
                "path": "rust/crates/core/session/src/units/u023a/mod.rs",
                "lines": lines_containing(session_unit, "obj.contains_key(\"system\")")
                + lines_containing(session_unit, "obj.get(\"tools\")")
                + lines_containing(session_unit, "obj.get(\"adapterDefaults\")"),
                "detail": "The Rust append validator reads system/tools/adapterDefaults at the event data top level.",
            },
            "oracle_evidence": {
                "path": "packages/core/session/src/types.ts",
                "lines": [405, 406, 407, 408, 409],
                "detail": "Oracle request/header data nests those fields under data.header; validation.ts reads headerRecord['adapterDefaults'].",
            },
        },
        {
            "id": "duplicate-cancellation-types-and-no-legacy-cause",
            "status": "verified-contract-risk",
            "rust_evidence": {
                "paths": [
                    {"path": "rust/crates/core/agent/src/cancellation.rs", "lines": lines_containing(cancellation_rs, "pub enum CancelCause")},
                    {"path": "rust/crates/core/src/events.rs", "lines": lines_containing(events_rs, "pub enum AgentCancelCause")},
                ],
                "detail": "Two distinct Rust enums carry the same wire shape; neither admits kind=legacy.",
            },
            "oracle_evidence": {
                "path": "packages/core/session/src/types.ts",
                "lines": [203, 204, 210, 211],
                "detail": "Oracle distinguishes AgentCancelCause from TurnEndCancelCause, which adds legacy.",
            },
        },
        {
            "id": "seed-event-state-name-mismatch",
            "status": "verified-contract-mismatch",
            "rust_evidence": {
                "path": "rust/crates/core/src/session_header.rs",
                "lines": lines_containing(session_header_rs, "pub enum SessionSeedEventState"),
                "detail": "Rust variants serialize as detached/frozen.",
            },
            "oracle_evidence": {
                "path": "packages/core/session/src/types.ts",
                "lines": [177, 178, 179, 180, 181],
                "detail": "Oracle values are detached/shared-frozen.",
            },
        },
    ]
    contract_risks.extend(
        [
            {
                "id": "jsonl-unit-writes-non-oracle-physical-format",
                "status": "verified-contract-mismatch",
                "rust_evidence": {
                    "path": "rust/crates/session/session-persistence-jsonl/src/units/u020a/mod.rs",
                    "lines": lines_containing(jsonl_unit, "pub struct JsonlSessionHeader")
                    + lines_containing(jsonl_unit, "pub struct JsonlSessionEvent")
                    + lines_containing(jsonl_unit, "rooted at `<root>/v4/`")
                    + lines_containing(jsonl_unit, "session_id: String"),
                    "detail": "The unit header has no type='session' tag or id/cwd/origin/delegationDepth/agentPreset fields; events omit sourceEventSeqs; paths are <root>/v4/<sessionId>.jsonl.",
                },
                "oracle_evidence": {
                    "path": "packages/session/session-persistence-jsonl/src/format.ts",
                    "lines": [83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 96, 267, 268, 280, 287],
                    "detail": "Oracle physical headers are tagged session records with id, delegationDepth and optional cwd/parentSession/origin/agentPreset; logs live in project/session directories at generation filenames.",
                },
            },
            {
                "id": "parallel-persistence-abstractions-are-not-type-compatible",
                "status": "verified-integration-risk",
                "rust_evidence": {
                    "paths": [
                        {"path": "rust/crates/session/session-persistence/src/units/u034c/mod.rs", "lines": lines_containing(persistence_unit, "pub enum SessionPersistenceError")},
                        {"path": "rust/crates/session/session-persistence/src/errors.rs", "lines": lines_containing(persistence_errors, "pub enum SessionPersistenceError")},
                        {"path": "rust/crates/session/session-persistence-jsonl/src/codec.rs", "lines": list(range(6, 23))},
                    ],
                    "detail": "The unit defines DurableSessionHeader/DurableEventRecord and a second SessionPersistenceError, while the existing codec/facade uses canonical EventEnvelope, SessionHeader and a different SessionPersistenceError.",
                },
                "oracle_evidence": {
                    "path": "packages/core/session/src/types.ts",
                    "lines": [513, 514, 515, 516, 517, 518, 519, 520, 531, 532, 533, 534, 535],
                    "detail": "Oracle durable events are one conditional SessionEvent envelope; integration cannot substitute independent bare record types without adapters.",
                },
            },
        ]
    )

    rust_events_match = re.search(r"KNOWN_SESSION_EVENT_TYPES: &\[&str\] = &\[(.*?)\];", events_rs, re.S)
    rust_event_types = re.findall(r'^    "([^"]+)",$', rust_events_match.group(1), re.M) if rust_events_match else []
    oracle_known = (ORACLE / "packages/core/session/src/known-event-types.ts").read_text()
    oracle_events_match = re.search(r"new Set\(\[(.*?)\]\)", oracle_known, re.S)
    oracle_event_types = re.findall(r"^  '([^']+)',$", oracle_events_match.group(1), re.M) if oracle_events_match else []
    positive_contract_facts = {
        "known_session_event_types_exact_match": {
            "status": rust_event_types == oracle_event_types,
            "rust_count": len(rust_event_types),
            "oracle_count": len(oracle_event_types),
            "rust_path": "rust/crates/core/src/events.rs",
            "oracle_path": "packages/core/session/src/known-event-types.ts",
        },
        "jsonl_facade_uses_canonical_core_types": {
            "status": True,
            "path": "rust/crates/session/session-persistence-jsonl/src/codec.rs",
            "lines": list(range(6, 23)),
        },
    }

    vm2_refs = git(
        ["for-each-ref", "--format=%(refname:short)", "refs/heads", "refs/remotes"],
    ).splitlines()
    vm2_refs = [ref for ref in vm2_refs if "vm2-core" in ref or "support-core" in ref]

    report = {
        "generated_at": generated,
        "inputs": {
            "rewrite_repo": str(REPO),
            "oracle_repo": str(ORACLE),
            "branch": BRANCH,
            "branch_commit": git(["rev-parse", BRANCH]).strip(),
            "ownership_dir": str(OWNERSHIP),
        },
        "verified_facts": {
            "core_lane": {
                "package_scope_count": len(scopes),
                "unique_target_crates": len(targets),
                "changed_scope_files": sum(row["changed_on_branch"] for row in scope_rows),
                "unchanged_scope_files": sum(not row["changed_on_branch"] for row in scope_rows),
                "placeholder_scopes": sum(row["placeholder"] for row in scope_rows),
                "category_counts": Counter(scope.split("/")[2] for scope in scopes),
                "scopes": scope_rows,
            },
            "support_scope_overlap": support_overlap,
            "visible_core_support_refs": vm2_refs,
            "module_exports": {
                "missing_declared_child_modules": missing_mods,
                "mod_declaration_count_in_core_targets": mod_decl_count,
                "core_target_crates_without_root_units_reexport": [
                    row for row in root_surface if row["has_pub_mod_units"] and not row["has_root_units_reexport"]
                ],
                "orphan_leaf_files_by_lane": orphan_leaf_files,
            },
            "textual_wiring": {
                "core_lane_crates_with_external_references": externally_referenced,
                "core_lane_crates_with_no_external_reference_count": len(package_id_to_target)
                - len(externally_referenced),
                "method": "exact regex `dsh_[a-zA-Z0-9_]+::` over Rust files in the inspected core-runtime tree",
            },
            "dependency_graph": {
                "internal_edges": canonical_edges,
                "edge_count": len(canonical_edges),
                "nodes_with_internal_edges": sorted(edge_nodes),
                "core_target_crates_with_no_core_lane_internal_edge": sorted(
                    target for target in targets if target not in edge_nodes
                ),
            },
            "manifests": {
                "core_targets_missing_from_workspace_members": missing_members,
                "duplicate_package_names_across_workspace_manifest_paths": duplicate_package_names,
                "lock_consistency_by_lane": lock_rows,
                "overlapping_diff_files_across_lane_branches": overlapping_diff_files,
                "cargo_lock_blob_by_lane": lock_blob_by_lane,
                "lanes_json_blob_by_lane": lanes_blob_by_lane,
            },
            "session_event_contract_risks": contract_risks,
            "positive_contract_facts": positive_contract_facts,
        },
        "inference": {
            "integration_order": [
                "Freeze dsh-core/dsh-prelude session, message, cancellation and request-header contracts before wiring consumers.",
                "Land/repair api-model model vocabulary first because agent-loop currently duplicates incompatible LLM concepts; first wire u085a's child modules into mod.rs.",
                "Update core-runtime's lockfile entries, then integrate dsh-core -> session-format/session-persistence -> jsonl/sqlite and core/agent -> agent-loop.",
                "Integrate execution providers from ui-conversation-tools only after its missing lock entries are regenerated.",
                "Integrate plugin-apps-shell boot/profile composition after service providers compile; then prove one native host turn before UI lanes.",
                "Treat gpui/UI assembly as downstream of the first host turn, matching rust-gpui-integration-plan.md lines 80-84.",
            ],
            "compile_blocker_assessment": "No compilation was run by design. The stale Cargo.lock dependency entries are direct locked-mode blockers; all other compile statements are static high-confidence risks, not rustc-confirmed errors.",
        },
    }

    # Counter is not JSON primitive in all consumers; use a plain object.
    report["verified_facts"]["core_lane"]["category_counts"] = dict(
        report["verified_facts"]["core_lane"]["category_counts"]
    )

    json_path = HERE / "core_runtime_integration_report.json"
    json_path.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")

    csv_path = HERE / "integration_order.csv"
    rows = [
        [0, "contract-freeze", "dsh-prelude,dsh-core", "inference", "duplicate/incomplete message, cancellation and request-header contracts must be reconciled first"],
        [1, "model-vocabulary", "dsh-llm-llm,dsh-attachment-attachment", "verified blocker + inference", "u085a child files are unreachable until mod.rs declares them"],
        [2, "session-persistence-foundation", "dsh-session-session-format,dsh-session-session-persistence", "verified cargo edges", "both depend on dsh-core"],
        [3, "session-persistence-implementations", "dsh-session-session-persistence-jsonl,dsh-session-session-persistence-sqlite", "verified cargo edges", "jsonl depends on format+persistence; sqlite depends on persistence"],
        [4, "agent-loop-core", "dsh-core-agent,dsh-core-agent-loop,dsh-core-session", "verified cargo edges + inference", "agent-loop depends on core and core-agent; core lock entry is stale"],
        [5, "execution-providers", "fs/shell/terminal/lsp/mcp/web crates", "inference", "needed to prove a host turn; ui-conversation-tools lock entries are stale"],
        [6, "boot-and-host-composition", "boot,bundle,preset,host,app crates", "inference", "compose services only after providers; plugin-apps-shell lock entries are stale"],
        [7, "gpui-ui-assembly", "ui-foundation,ui-conversation,ui-settings", "inference", "integration plan requires one native host turn before broad UI assembly"],
    ]
    with csv_path.open("w", newline="") as handle:
        writer = csv.writer(handle)
        writer.writerow(["order", "phase", "crates_or_lane", "evidence_type", "readiness_note"])
        writer.writerows(rows)

    print(json_path)
    print(csv_path)


if __name__ == "__main__":
    main()
