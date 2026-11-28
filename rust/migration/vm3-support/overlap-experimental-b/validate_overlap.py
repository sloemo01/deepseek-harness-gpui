#!/usr/bin/env python3
"""Read-only overlap validator for lane experimental-b.

Generates a machine-readable reconciliation report from the copied ownership
manifests, the GPUI rewrite repository refs, and the TypeScript oracle. It never
mutates git state and performs no compilation.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent
DEFAULT_TARGET = Path("/Users/devin/repos/deepseek-harness-gpui")
DEFAULT_ORACLE = Path("/Users/devin/repos/deepseek-harness")
DEFAULT_OWNERSHIP = ROOT.parent / "ownership"
LANE_REF = "origin/devin/lane-experimental-b"
BASE_REF = "origin/main"
VISIBLE_SUPPORT_REFS = ["origin/devin/support-experimental-forge-ui"]
LANE_DIFF_PREFIXES = ["rust/crates/experimental", "rust/crates/test-support", "rust/crates/util"]


def git(repo: Path, *args: str, check: bool = True) -> str:
    result = subprocess.run(
        ["git", "-C", str(repo), *args],
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    if check and result.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)} failed: {result.stderr.strip()}")
    return result.stdout


def git_lines(repo: Path, ref: str, path: str) -> list[str]:
    return git(repo, "show", f"{ref}:{path}").splitlines()


def oracle_lines(oracle: Path, path: str) -> list[str]:
    return (oracle / path).read_text(encoding="utf-8").splitlines()


def matching_lines(lines: list[str], pattern: str) -> list[int]:
    return [index + 1 for index, line in enumerate(lines) if pattern in line]


def ref_exists(repo: Path, ref: str) -> bool:
    return subprocess.run(
        ["git", "-C", str(repo), "rev-parse", "--verify", "--quiet", ref],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    ).returncode == 0


def object_exists(repo: Path, object_name: str) -> bool:
    return subprocess.run(
        ["git", "-C", str(repo), "cat-file", "-e", object_name],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    ).returncode == 0


def diff_files(repo: Path, base: str, ref: str) -> list[str]:
    out = git(repo, "diff", "--name-only", f"{base}...{ref}", "--", *LANE_DIFF_PREFIXES)
    return sorted(line for line in out.splitlines() if line)


# Curated findings. Patterns are validated against the exact refs below; line
# numbers in the output are therefore evidence, not hand-copied decoration.
FINDINGS: list[dict[str, Any]] = [
    {
        "id": "EXPB-TIMEOUT-001",
        "classification": "verified-divergence",
        "severity": "high",
        "scope": "rust/crates/util/timeout/src/units/u068c",
        "summary": "IdleWatchdog upstream cancellation is returned as the watchdog TimeoutReason; the oracle requires upstream cancellation never to settle or shorten the demand wait.",
        "lane_evidence": [
            {"path": "rust/crates/util/timeout/src/units/u068c/mod.rs", "pattern": "pub async fn next"},
            {"path": "rust/crates/util/timeout/src/units/u068c/mod.rs", "pattern": "() = self.token.cancelled() => Err(self.state.reason.clone())"},
            {"path": "rust/crates/util/timeout/src/units/u068c/mod.rs", "pattern": "upstream.cancelled().await"},
        ],
        "oracle_evidence": [
            {"path": "packages/util/timeout/src/index.ts", "pattern": "never shortens the wait"},
            {"path": "packages/util/timeout/src/index.ts", "pattern": "async next<T>"},
            {"path": "packages/util/timeout/src/index.ts", "pattern": "Promise.race"},
        ],
        "reconciliation": "Represent the timeout expiry independently from the fused upstream/token notification. next() may lose only to this watchdog's own timeout; upstream cancellation must remain ordinary cancellation and must not be misclassified as TimeoutReason.",
    },
    {
        "id": "EXPB-RIPGREP-001",
        "classification": "verified-divergence",
        "severity": "high",
        "scope": "rust/crates/util/ripgrep/src/units/u075b",
        "summary": "The Rust port silently falls back to `rg` on PATH although the oracle explicitly forbids a system executable fallback.",
        "lane_evidence": [
            {"path": "rust/crates/util/ripgrep/src/units/u075b/mod.rs", "pattern": "PathBuf::from(\"rg\")"},
            {"path": "rust/crates/util/ripgrep/src/units/u075b/mod.rs", "pattern": "to `rg` on PATH"},
        ],
        "oracle_evidence": [
            {"path": "packages/util/ripgrep/src/index.ts", "pattern": "No system executable or remote fallback is used"},
            {"path": "packages/util/ripgrep/src/index.ts", "pattern": "@vscode/ripgrep"},
        ],
        "reconciliation": "Do not merge the PATH fallback as parity behavior. Resolve a packaged sidecar or fail resolution loudly; any development-only fallback needs an explicit integration decision outside the unit semantics.",
    },
    {
        "id": "EXPB-MOCK-001",
        "classification": "verified-divergence",
        "severity": "high",
        "scope": "rust/crates/test-support/llm-mock-server/src/units/u081b",
        "summary": "Forced-reset mock behaviors are not wire-faithful: the lane implementation closes a streaming channel cleanly and documents that axum cannot distinguish this from a clean end.",
        "lane_evidence": [
            {"path": "rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs", "pattern": "closest a safe-Rust axum transport comes to destroying the socket"},
            {"path": "rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs", "pattern": "with_graceful_shutdown"},
        ],
        "oracle_evidence": [
            {"path": "packages/test-support/llm-mock-server/src/index.ts", "pattern": "response.destroy()"},
            {"path": "packages/test-support/llm-mock-server/src/index.ts", "pattern": "server.closeAllConnections()"},
        ],
        "reconciliation": "Use or add a transport seam that can abort/destroy sockets for connection_reset, stream_disconnect, and partial_disconnect, and can close stalled connections during server close. Until then the mock cannot validate the oracle's reset-recovery behavior.",
    },
    {
        "id": "EXPB-MOCK-002",
        "classification": "verified-divergence",
        "severity": "high",
        "scope": "rust/crates/test-support/llm-mock-server/src/units/u081b",
        "summary": "Messages routing and request records lose oracle path behavior: the oracle accepts any POST path ending in `/v1/messages` and records the original path, while the lane registers only exact `/v1/messages` and hardcodes that path in every record.",
        "lane_evidence": [
            {"path": "rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs", "pattern": "path: \"/v1/messages\".to_string()"},
            {"path": "rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs", "pattern": "\"/v1/messages\","},
        ],
        "oracle_evidence": [
            {"path": "packages/test-support/llm-mock-server/src/index.ts", "pattern": "path.endsWith('/v1/messages')"},
            {"path": "packages/test-support/llm-mock-server/src/index.ts", "pattern": "const path = new URL"},
        ],
        "reconciliation": "Route by the oracle suffix rule and store the request URI path in MockLlmRequestRecord.path before comparing implementations.",
    },
    {
        "id": "EXPB-MOCK-003",
        "classification": "verified-divergence",
        "severity": "medium",
        "scope": "rust/crates/test-support/llm-mock-server/src/units/u081b",
        "summary": "`wrong_content_type` is collapsed into the normal SSE response path; the lane always emits `text/event-stream` for streaming outcomes instead of `application/json` for that behavior.",
        "lane_evidence": [
            {"path": "rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs", "pattern": "\"wrong_content_type\" | \"success\""},
            {"path": "rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs", "pattern": ".header(\"content-type\", \"text/event-stream; charset=utf-8\")"},
        ],
        "oracle_evidence": [
            {"path": "packages/test-support/llm-mock-server/src/index.ts", "pattern": "openSse(response, 'application/json')"},
        ],
        "reconciliation": "Carry a content-type in BehaviorResult and assert the wrong_content_type wire header in focused tests.",
    },
    {
        "id": "EXPB-MOCK-004",
        "classification": "verified-gap",
        "severity": "high",
        "scope": "rust/crates/test-support/llm-mock-server/src/units/u081b",
        "summary": "The Rust server has no usable onEvent telemetry observer: the oracle option and emit path are absent even though event types exist in Rust.",
        "lane_evidence": [
            {"path": "rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs", "pattern": "pub struct MockLlmServerOptions"},
            {"path": "rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs", "absent_pattern": "on_event"},
        ],
        "oracle_evidence": [
            {"path": "packages/test-support/llm-mock-server/src/index.ts", "pattern": "readonly onEvent?"},
            {"path": "packages/test-support/llm-mock-server/src/index.ts", "pattern": "function emit"},
        ],
        "reconciliation": "Add observer telemetry with observer-failure containment, or document a deliberate native test-harness API replacement and update consumers accordingly.",
    },
    {
        "id": "EXPB-MOCK-005",
        "classification": "verified-gap",
        "severity": "high",
        "scope": "rust/crates/test-support/llm-mock-server/src/units/u081b",
        "summary": "The CLI half of the TypeScript unit is absent: no parseMockLlmCliArgs equivalent, usage text, connection-refused pseudo-behavior, bin entry, or native binary target exists in the lane crate.",
        "lane_evidence": [
            {"path": "rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs", "absent_pattern": "parse_mock_llm_cli_args"},
            {"path": "rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs", "absent_pattern": "connection_refused"},
        ],
        "oracle_evidence": [
            {"path": "packages/test-support/llm-mock-server/src/cli.ts", "pattern": "export function parseMockLlmCliArgs"},
            {"path": "packages/test-support/llm-mock-server/src/cli.ts", "pattern": "CONNECTION_REFUSED_BEHAVIOR"},
            {"path": "packages/test-support/llm-mock-server/src/bin.ts", "pattern": "startMockLlmServer"},
        ],
        "reconciliation": "Port the CLI parser and entrypoint or explicitly split CLI ownership before accepting either implementation as complete.",
    },
    {
        "id": "EXPB-MOCK-006",
        "classification": "inference-risk",
        "severity": "medium",
        "scope": "rust/crates/test-support/llm-mock-server/src/units/u081b",
        "summary": "Random behavior order is unlikely to be seed-compatible: the oracle iterates insertion-ordered object entries, while the lane stores weights in HashMap and iterates unordered entries.",
        "lane_evidence": [
            {"path": "rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs", "pattern": "HashMap<String, f64>"},
            {"path": "rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs", "pattern": "for (behavior, weight) in configured"},
        ],
        "oracle_evidence": [
            {"path": "packages/test-support/llm-mock-server/src/index.ts", "pattern": "DEFAULT_MOCK_LLM_RANDOM_WEIGHTS"},
            {"path": "packages/test-support/llm-mock-server/src/index.ts", "pattern": "Object.entries(configuredWeights)"},
        ],
        "reconciliation": "Use an ordered map/vector preserving author order, then compare seeded sequences against the TypeScript oracle. This is an inference-risk because the unordered implementation may coincidentally match for some seeds.",
    },
    {
        "id": "EXPB-MOCK-007",
        "classification": "verified-divergence",
        "severity": "medium",
        "scope": "rust/crates/test-support/llm-mock-server/src/units/u081b",
        "summary": "Tool argument splitting uses byte offsets in Rust but UTF-16 string offsets in TypeScript; non-ASCII valid JSON can split differently and can panic at a non-character boundary.",
        "lane_evidence": [
            {"path": "rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs", "pattern": "let midpoint = (resolved.tool_arguments.len() / 2).max(1)"},
            {"path": "rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs", "pattern": "resolved.tool_arguments[..midpoint]"},
        ],
        "oracle_evidence": [
            {"path": "packages/test-support/llm-mock-server/src/index.ts", "pattern": "const midpoint = Math.max(1, Math.floor(options.toolArguments.length / 2))"},
            {"path": "packages/test-support/llm-mock-server/src/index.ts", "pattern": "options.toolArguments.slice(0, midpoint)"},
        ],
        "reconciliation": "At minimum make slicing Unicode-safe; for exact oracle parity define how UTF-16-offset splitting is represented in Rust and add non-ASCII cases.",
    },
    {
        "id": "EXPB-ATOMIC-001",
        "classification": "verified-gap",
        "severity": "medium",
        "scope": "rust/crates/util/atomic-write/src/units/u077b",
        "summary": "File-lock acquisition cancellation is absent: the oracle's FileLockOptions.signal is checked before acquisition/operation and during waits, but the lane options contain only wait_ms.",
        "lane_evidence": [
            {"path": "rust/crates/util/atomic-write/src/units/u077b/mod.rs", "pattern": "pub struct FileLockOptions"},
            {"path": "rust/crates/util/atomic-write/src/units/u077b/mod.rs", "pattern": "pub wait_ms: Option<u64>"},
            {"path": "rust/crates/util/atomic-write/src/units/u077b/mod.rs", "absent_pattern": "pub signal"},
        ],
        "oracle_evidence": [
            {"path": "packages/util/atomic-write/src/index.ts", "pattern": "signal?: AbortSignal"},
            {"path": "packages/util/atomic-write/src/index.ts", "pattern": "throwIfAborted"},
        ],
        "reconciliation": "Add a Rust cancellation-token option and test cancellation before, during, and after acquisition; reconcile this API with whichever support implementation owns the final crate.",
    },
    {
        "id": "EXPB-MANIFEST-001",
        "classification": "verified-gap",
        "severity": "medium",
        "scope": "rust/crates/util/package-manifest/src/units/u079b",
        "summary": "Client-module artifact types are only skeletal: factory, meta factory, stylesheet descriptor/context, and bundle require shapes are not represented; serde defaults also weaken oracle-required name/version/platform/patch fields and the required English localized-text fallback.",
        "lane_evidence": [
            {"path": "rust/crates/util/package-manifest/src/units/u079b/mod.rs", "pattern": "pub struct DshClientModuleManifest"},
            {"path": "rust/crates/util/package-manifest/src/units/u079b/mod.rs", "pattern": "pub enum LocalizedText"},
            {"path": "rust/crates/util/package-manifest/src/units/u079b/mod.rs", "pattern": "#[serde(crate = \"dsh_prelude::serde\", default)]"},
        ],
        "oracle_evidence": [
            {"path": "packages/util/package-manifest/src/client-module.ts", "pattern": "export interface ClientModuleStylesheetDescriptor"},
            {"path": "packages/util/package-manifest/src/client-module.ts", "pattern": "export type ClientModuleFactory"},
            {"path": "packages/util/package-manifest/src/types.ts", "pattern": "readonly en: string"},
        ],
        "reconciliation": "Decide whether the Rust crate is a pure manifest schema or owns the JS bridge metadata. If pure schema, enforce required fields and localized-text invariants at parser boundaries; if bridge metadata is in scope, port the full type surface.",
    },
    {
        "id": "EXPB-LAUNCHENV-001",
        "classification": "verified-gap",
        "severity": "medium",
        "scope": "rust/crates/util/launch-environment/src/units/u078a",
        "summary": "The Cordis integration surface is absent: the oracle exports DSH_LAUNCH_ENVIRONMENT_KEY and launchEnvironmentOf(ctx), while the lane supplies only a process-environment fallback helper.",
        "lane_evidence": [
            {"path": "rust/crates/util/launch-environment/src/units/u078a/mod.rs", "pattern": "pub fn process_environment_snapshot"},
            {"path": "rust/crates/util/launch-environment/src/units/u078a/mod.rs", "absent_pattern": "DSH_LAUNCH_ENVIRONMENT_KEY"},
        ],
        "oracle_evidence": [
            {"path": "packages/util/launch-environment/src/index.ts", "pattern": "DSH_LAUNCH_ENVIRONMENT_KEY"},
            {"path": "packages/util/launch-environment/src/index.ts", "pattern": "export function launchEnvironmentOf"},
        ],
        "reconciliation": "Wire the snapshot into the native context/composition seam when that seam exists; do not treat process_environment_snapshot as proof of launcher integration.",
    },
    {
        "id": "EXPB-TEXTSEARCH-001",
        "classification": "integration-note",
        "severity": "high",
        "scope": "rust/crates/util/text-search/src/units/u078a",
        "summary": "The lane implements the unit but does not re-export it from the crate root, unlike the other completed utility crates in the same branch.",
        "lane_evidence": [
            {"path": "rust/crates/util/text-search/src/lib.rs", "absent_pattern": "pub use units::u078a::*"},
            {"path": "rust/crates/util/text-search/src/units/u078a/mod.rs", "pattern": "pub struct TextSearchIndex"},
        ],
        "oracle_evidence": [
            {"path": "packages/util/text-search/src/index.ts", "pattern": "export class TextSearchIndex"},
        ],
        "reconciliation": "Whichever implementation survives must expose the intended crate-root API or update all consumers to the versioned unit path deliberately.",
    },
    {
        "id": "EXPB-TEXTSEARCH-002",
        "classification": "inference-risk",
        "severity": "medium",
        "scope": "rust/crates/util/text-search/src/units/u078a",
        "summary": "The port explicitly states that exact fuzzy numeric scores differ from fuzzysort. Tier ordering is claimed to be preserved, but result ordering parity is not proven by the implementation evidence.",
        "lane_evidence": [
            {"path": "rust/crates/util/text-search/src/units/u078a/mod.rs", "pattern": "exact numeric output differs"},
            {"path": "rust/crates/util/text-search/src/units/u078a/mod.rs", "pattern": "fn subsequence_score"},
        ],
        "oracle_evidence": [
            {"path": "packages/util/text-search/src/index.ts", "pattern": "export class TextSearchIndex"},
        ],
        "reconciliation": "Build a small oracle case matrix around prefix/substring/subsequence/camel/unspaced-script ties before selecting or merging implementations. Treat output-order divergence as unproven rather than verified.",
    },
    {
        "id": "EXPB-CHUNKED-001",
        "classification": "integration-note",
        "severity": "medium",
        "scope": "rust/crates/util/chunked-list/src/units/u074c",
        "summary": "Checkpoint validation is manual rather than schema-composed: serde can deserialize structurally invalid empty/oversized chunks unless callers invoke validate_chunked_list.",
        "lane_evidence": [
            {"path": "rust/crates/util/chunked-list/src/units/u074c/mod.rs", "pattern": "pub fn validate_chunked_list"},
        ],
        "oracle_evidence": [
            {"path": "packages/util/chunked-list/src/index.ts", "pattern": "export function chunkedListSchema"},
        ],
        "reconciliation": "Every durable/checkpoint reader must call validation immediately after deserialization, or the final implementation should use a deserializer that enforces the invariant itself.",
    },
]


COMPLETENESS_BY_SCOPE = {
    "rust/crates/test-support/llm-mock-server/src/units/u081b": {
        "assessment": "partial-material-divergence",
        "notes": "HTTP/SSE skeleton exists, but CLI and telemetry are absent and reset/path/content-type behavior diverges.",
    },
    "rust/crates/util/atomic-write/src/units/u077b": {
        "assessment": "partial-mostly-core",
        "notes": "Atomic replacement and lock takeover are substantially present; cancellation is absent and platform randomness/error-shape details differ.",
    },
    "rust/crates/util/chunked-list/src/units/u074c": {
        "assessment": "mostly-complete-with-validation-integration-requirement",
        "notes": "Persistent append/iteration behavior is present; checkpoint invariants require explicit validation integration.",
    },
    "rust/crates/util/crypto/src/units/u083b": {
        "assessment": "mostly-complete-static-inspection",
        "notes": "Base64 and RFC9562 v4 UUID generation are present; no material oracle divergence was verified in static inspection.",
    },
    "rust/crates/util/error/src/units/u077b": {
        "assessment": "adapted-core",
        "notes": "Code/message/cause are represented, but Rust cannot reproduce JavaScript subclassing; downstream error-shape consumers must be checked.",
    },
    "rust/crates/util/launch-environment/src/units/u078a": {
        "assessment": "partial",
        "notes": "Layer precedence and SSH detection are present; composition/context integration is absent.",
    },
    "rust/crates/util/package-manifest/src/units/u079b": {
        "assessment": "partial",
        "notes": "Manifest structs exist, but client module artifact types and parser-boundary invariants are incomplete.",
    },
    "rust/crates/util/ripgrep/src/units/u075b": {
        "assessment": "partial-material-divergence",
        "notes": "Line reading exists; packaged-binary resolution violates the oracle no-system-fallback contract and subprocess abstraction is narrowed.",
    },
    "rust/crates/util/text-search/src/units/u078a": {
        "assessment": "partial-unproven-ranking-parity",
        "notes": "Index/search structure exists; exact fuzzysort scoring differs and crate-root export is missing.",
    },
    "rust/crates/util/timeout/src/units/u068c": {
        "assessment": "partial-material-divergence",
        "notes": "Deadline and watchdog skeletons exist; upstream cancellation behavior in IdleWatchdog diverges materially.",
    },
    "rust/crates/util/workspace-path/src/units/u076c": {
        "assessment": "mostly-complete-static-inspection",
        "notes": "Path/display/address grammar helpers are present; no material oracle divergence was verified in static inspection.",
    },
}


def load_inputs(ownership: Path) -> tuple[dict[str, Any], dict[str, Any], dict[str, Any]]:
    report = json.loads((ownership / "dsh-ownership-report.json").read_text(encoding="utf-8"))
    lanes = json.loads((ownership / "lanes.json").read_text(encoding="utf-8"))
    support = json.loads((ownership / "shared-support-assignments.json").read_text(encoding="utf-8"))
    return report, lanes, support


def validate_evidence(target: Path, oracle: Path) -> list[dict[str, Any]]:
    validated = []
    for finding in FINDINGS:
        item = {key: value for key, value in finding.items() if key not in {"lane_evidence", "oracle_evidence"}}
        item["lane_evidence"] = []
        item["oracle_evidence"] = []
        for evidence in finding["lane_evidence"]:
            lines = git_lines(target, LANE_REF, evidence["path"])
            row = dict(evidence)
            if "pattern" in evidence:
                row["lines"] = matching_lines(lines, evidence["pattern"])
                row["verified"] = bool(row["lines"])
            else:
                row["verified"] = not matching_lines(lines, evidence["absent_pattern"])
            item["lane_evidence"].append(row)
        for evidence in finding["oracle_evidence"]:
            lines = oracle_lines(oracle, evidence["path"])
            row = dict(evidence)
            if "pattern" in evidence:
                row["lines"] = matching_lines(lines, evidence["pattern"])
                row["verified"] = bool(row["lines"])
            else:
                row["verified"] = not matching_lines(lines, evidence["absent_pattern"])
            item["oracle_evidence"].append(row)
        item["evidence_verified"] = all(row["verified"] for row in item["lane_evidence"] + item["oracle_evidence"])
        validated.append(item)
    return validated


def build_report(target: Path, oracle: Path, ownership: Path) -> dict[str, Any]:
    ownership_report, lanes_doc, support_doc = load_inputs(ownership)
    broad_lane = next(lane for lane in lanes_doc["lanes"] if lane["lane"] == "experimental-b")
    original_entries = broad_lane["packages"]
    report_lane = next(lane for lane in ownership_report["original_broad_lanes"] if lane["lane"] == "experimental-b")
    reassigned_entries = report_lane["reassigned_package_entries"]
    retained_entries = report_lane["retained_residual_package_entries"]

    lane_files = diff_files(target, BASE_REF, LANE_REF)
    reassigned_scopes = sorted(entry["target_scope"] for entry in reassigned_entries)
    overlap_scope_files = [
        path for path in lane_files if any(path.startswith(scope + "/") for scope in reassigned_scopes)
    ]
    adjacent_files = [path for path in lane_files if path not in overlap_scope_files]

    lane_nonplaceholder = []
    main_placeholder_count = 0
    for entry in original_entries:
        mod_path = entry["target_scope"] + "/mod.rs"
        main_text = git(target, "show", f"{BASE_REF}:{mod_path}")
        lane_text = git(target, "show", f"{LANE_REF}:{mod_path}")
        if "Replace this placeholder" in main_text:
            main_placeholder_count += 1
        if "Replace this placeholder" not in lane_text:
            lane_nonplaceholder.append(entry["target_scope"])

    support_entries = []
    relevant_support_names = sorted(
        name for name, lane in support_doc.items() if any(pkg.get("original_lane") == "experimental-b" for pkg in lane["packages"])
    )
    support_lanes_report = {lane["lane"]: lane for lane in ownership_report["support_lanes"]}
    for name in relevant_support_names:
        support_lane = support_doc[name]
        report_support = support_lanes_report.get(name, {})
        head = report_support.get("head")
        branch = report_support.get("branch")
        scoped_entries = [pkg for pkg in support_lane["packages"] if pkg.get("original_lane") == "experimental-b"]
        support_entries.append(
            {
                "lane": name,
                "branch": branch,
                "head_from_ownership_snapshot": head,
                "workflow_status_at_snapshot": report_support.get("workflow_agent_status"),
                "worktree_kind": report_support.get("worktree_kind"),
                "entry_count": len(scoped_entries),
                "loc": sum(pkg["loc"] for pkg in scoped_entries),
                "target_scopes": sorted(pkg["target_scope"] for pkg in scoped_entries),
                "branch_ref_visible_in_target_repo": bool(branch and ref_exists(target, "origin/" + branch)),
                "snapshot_head_object_visible_in_target_repo": bool(head and object_exists(target, head)),
            }
        )

    visible_intersections = {}
    visible_support_diffs = {}
    for ref in VISIBLE_SUPPORT_REFS:
        if ref_exists(target, ref):
            support_files = diff_files(target, BASE_REF, ref)
            visible_intersections[ref] = sorted(set(lane_files) & set(support_files))
            visible_support_diffs[ref] = {
                "file_count_under_relevant_roots": len(support_files),
                "files": support_files,
            }

    scope_inventory = []
    owner_by_scope = {}
    for name in relevant_support_names:
        for pkg in support_doc[name]["packages"]:
            if pkg.get("original_lane") == "experimental-b":
                owner_by_scope[pkg["target_scope"]] = name
    for entry in sorted(reassigned_entries, key=lambda row: row["target_scope"]):
        scope = entry["target_scope"]
        scope_inventory.append(
            {
                "target_scope": scope,
                "unit_id": entry["unit_id"],
                "support_owner": owner_by_scope.get(scope),
                "source_package": entry["source"],
                "oracle_files": entry["files"],
                "oracle_loc": entry["loc"],
                "lane_branch_replaces_placeholder": scope in lane_nonplaceholder,
                "lane_branch_files_inside_scope": sorted(path for path in overlap_scope_files if path.startswith(scope + "/")),
                "static_completeness": COMPLETENESS_BY_SCOPE.get(scope),
            }
        )

    retained_inventory = [
        {
            "target_scope": entry["target_scope"],
            "unit_id": entry["unit_id"],
            "source_package": entry["source"],
            "oracle_files": entry["files"],
            "oracle_loc": entry["loc"],
            "lane_branch_replaces_placeholder": entry["target_scope"] in lane_nonplaceholder,
        }
        for entry in sorted(retained_entries, key=lambda row: row["target_scope"])
    ]

    findings = validate_evidence(target, oracle)
    failed_evidence = [finding["id"] for finding in findings if not finding["evidence_verified"]]

    return {
        "schema": "dsh-vm3-overlap-experimental-b-v1",
        "generated_by": "validate_overlap.py",
        "readonly_validation_only": True,
        "inputs": {
            "target_repo": str(target),
            "oracle_repo": str(oracle),
            "ownership_dir": str(ownership),
            "base_ref": BASE_REF,
            "lane_ref": LANE_REF,
            "base_head": git(target, "rev-parse", BASE_REF).strip(),
            "lane_head": git(target, "rev-parse", LANE_REF).strip(),
            "ownership_generated_at": ownership_report["generated_at"],
        },
        "verified_facts": {
            "original_experimental_b_package_entries": len(original_entries),
            "reassigned_to_support_package_entries": len(reassigned_entries),
            "retained_residual_package_entries": len(retained_entries),
            "main_placeholder_scope_count": main_placeholder_count,
            "lane_nonplaceholder_scope_count": len(lane_nonplaceholder),
            "lane_nonplaceholder_scopes": lane_nonplaceholder,
            "lane_diff_file_count_under_relevant_roots": len(lane_files),
            "lane_diff_files": lane_files,
            "exact_target_scope_overlap_files": overlap_scope_files,
            "adjacent_lane_integration_files": adjacent_files,
            "visible_support_branch_intersections": visible_intersections,
            "visible_support_branch_diffs": visible_support_diffs,
            "reassigned_scope_inventory": scope_inventory,
            "retained_residual_inventory": retained_inventory,
            "support_lane_ref_visibility": support_entries,
            "ownership_overlap_file_count_at_snapshot": report_lane["files_in_reassigned_support_scopes_count"],
            "ownership_overlap_files_at_snapshot": report_lane["files_in_reassigned_support_scopes"],
        },
        "behavior_findings": findings,
        "inferences_and_limits": [
            "No Rust compilation or test execution was performed, per resource constraints; compile correctness is unverified.",
            "Only origin/devin/support-experimental-forge-ui is visible as a support implementation ref in the target repository. Most sparse support-lane heads named in the ownership snapshot are not objects in this repository, so direct support-vs-lane behavior diffs are impossible here. The vm1 snapshot head hash is present only because it is the shared ownership-assignment commit; object presence is not evidence of an implementation commit.",
            "Static oracle comparison can prove the listed divergences/gaps, but absence of additional findings is not proof of parity.",
            "Fuzzy-search ordering and seeded random-order notes are inference risks because runtime case matrices were not executed.",
        ],
        "validation": {
            "failed_evidence_ids": failed_evidence,
            "ok": not failed_evidence,
        },
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", type=Path, default=DEFAULT_TARGET)
    parser.add_argument("--oracle", type=Path, default=DEFAULT_ORACLE)
    parser.add_argument("--ownership", type=Path, default=DEFAULT_OWNERSHIP)
    parser.add_argument("--out", type=Path, default=ROOT / "overlap-report.json")
    args = parser.parse_args()

    report = build_report(args.target, args.oracle, args.ownership)
    args.out.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(json.dumps({"out": str(args.out), "ok": report["validation"]["ok"], "failed": report["validation"]["failed_evidence_ids"]}, sort_keys=True))
    return 0 if report["validation"]["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
