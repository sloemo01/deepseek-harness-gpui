#!/usr/bin/env python3
"""Read-only overlap validator for api-model/support-lane reconciliation.

The script inspects git blobs without mutating either repository. It writes
overlap_report.json and file_matrix.csv beside itself by default.
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import os
import subprocess
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
DEFAULT_REPO = "/Users/devin/repos/deepseek-harness-gpui"
DEFAULT_ORACLE = "/Users/devin/repos/deepseek-harness"
DEFAULT_OWNERSHIP = HERE.parent / "ownership"
BASE_REF = "523892642c4e59f0cf62cba89a390bd59cd19aed"
LANE_REF = "origin/devin/lane-api-model"
SUPPORT_LLM_REF = "origin/devin/support-llm-typert"
VM1_REPORTED_HEAD = "07e43aaa54b5ec803acc8f1c6e67d2ef8906c415"
SUPPORT_LLM_REPORTED_HEAD = "f1af6506089df22a38506cd62a7eec43ea6aed23"


def git(repo: str, *args: str, check: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", "-C", repo, *args],
        text=True,
        capture_output=True,
        check=check,
    )


def ref_exists(repo: str, ref: str) -> bool:
    return git(repo, "rev-parse", "--verify", ref, check=False).returncode == 0


def object_exists(repo: str, oid: str) -> bool:
    return git(repo, "cat-file", "-e", oid, check=False).returncode == 0


def blob(repo: str, ref: str, path: str) -> str | None:
    result = git(repo, "show", f"{ref}:{path}", check=False)
    return result.stdout if result.returncode == 0 else None


def blob_info(repo: str, ref: str, path: str) -> dict[str, Any]:
    text = blob(repo, ref, path)
    if text is None:
        return {"present": False}
    return {
        "present": True,
        "sha256_12": hashlib.sha256(text.encode()).hexdigest()[:12],
        "lines": text.count("\n") + (0 if text.endswith("\n") or not text else 1),
    }


def diff_files(repo: str, base: str, ref: str, scopes: list[str]) -> list[dict[str, str]]:
    result = git(repo, "diff", "--name-status", base, ref, "--", *scopes)
    rows: list[dict[str, str]] = []
    for line in result.stdout.splitlines():
        if not line:
            continue
        parts = line.split("\t")
        rows.append({"status": parts[0], "file": parts[-1]})
    return rows


def line_hits(text: str | None, needle: str) -> list[int]:
    if text is None:
        return []
    return [index + 1 for index, line in enumerate(text.splitlines()) if needle in line]


def oracle_line_hits(oracle: str, path: str, needle: str) -> list[int]:
    full = Path(oracle) / path
    if not full.exists():
        return []
    return line_hits(full.read_text(), needle)


def cite(repo: str, ref: str, path: str, needle: str) -> dict[str, Any]:
    return {"ref": ref, "path": path, "symbol": needle, "lines": line_hits(blob(repo, ref, path), needle)}


def oracle_cite(oracle: str, path: str, needle: str) -> dict[str, Any]:
    return {"ref": "typescript-oracle-worktree", "path": path, "symbol": needle, "lines": oracle_line_hits(oracle, path, needle)}


def public_symbols(text: str | None) -> list[dict[str, Any]]:
    if text is None:
        return []
    import re

    pattern = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)(?:async\s+)?(fn|struct|enum|trait|type|const)\s+([A-Za-z_][A-Za-z0-9_]*)")
    return [
        {"line": index + 1, "kind": match.group(1), "name": match.group(2)}
        for index, line in enumerate(text.splitlines())
        if (match := pattern.match(line))
    ]


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--repo", default=DEFAULT_REPO)
    parser.add_argument("--oracle", default=DEFAULT_ORACLE)
    parser.add_argument("--ownership", default=str(DEFAULT_OWNERSHIP))
    parser.add_argument("--output-dir", default=str(HERE))
    args = parser.parse_args()

    ownership = json.loads((Path(args.ownership) / "dsh-ownership-report.json").read_text())
    api = next(item for item in ownership["original_broad_lanes"] if item["lane"] == "api-model")
    entries = api["reassigned_package_entries"]
    scopes = [entry["target_scope"] for entry in entries]

    refs = {
        "base": BASE_REF,
        "lane_api_model": LANE_REF,
        "support_llm_typert_visible": SUPPORT_LLM_REF,
    }
    ref_state = {}
    for name, ref in refs.items():
        exists = ref_exists(args.repo, ref)
        resolved = git(args.repo, "rev-parse", ref, check=False).stdout.strip() if exists else None
        ref_state[name] = {"ref": ref, "exists": exists, "resolved_object": resolved}
    object_state = {
        "vm1_api_surface_reported_head": {
            "object": VM1_REPORTED_HEAD,
            "exists_in_visible_repository": object_exists(args.repo, VM1_REPORTED_HEAD),
        },
        "support_llm_typert_reported_head": {
            "object": SUPPORT_LLM_REPORTED_HEAD,
            "exists_in_visible_repository": object_exists(args.repo, SUPPORT_LLM_REPORTED_HEAD),
        },
    }

    lane_diff = diff_files(args.repo, BASE_REF, LANE_REF, scopes)
    support_diff = diff_files(args.repo, BASE_REF, SUPPORT_LLM_REF, scopes)
    lane_by_scope: dict[str, list[dict[str, str]]] = {scope: [] for scope in scopes}
    support_by_scope: dict[str, list[dict[str, str]]] = {scope: [] for scope in scopes}
    for row in lane_diff:
        scope = next(scope for scope in scopes if row["file"].startswith(scope + "/"))
        lane_by_scope[scope].append(row)
    for row in support_diff:
        scope = next(scope for scope in scopes if row["file"].startswith(scope + "/"))
        support_by_scope[scope].append(row)

    matrix: list[dict[str, Any]] = []
    for entry in entries:
        scope = entry["target_scope"]
        lane_files = [row["file"] for row in lane_by_scope[scope]]
        support_files = [row["file"] for row in support_by_scope[scope]]
        exact_overlap = sorted(set(lane_files) & set(support_files))
        file_details = {}
        for path in sorted(set(lane_files) | set(support_files)):
            file_details[path] = {
                "base": blob_info(args.repo, BASE_REF, path),
                "lane_api_model": blob_info(args.repo, LANE_REF, path),
                "support_llm_typert_visible": blob_info(args.repo, SUPPORT_LLM_REF, path),
            }
        matrix.append(
            {
                "owner": entry["current_owner"],
                "unit_id": entry["unit_id"],
                "source_package": entry["source"],
                "crate": entry["crate"],
                "target_scope": scope,
                "oracle_loc": entry["loc"],
                "lane_changed_files": lane_files,
                "support_llm_visible_changed_files": support_files,
                "exact_file_intersection": exact_overlap,
                "lane_only_changed_files": sorted(set(lane_files) - set(support_files)),
                "support_only_changed_files": sorted(set(support_files) - set(lane_files)),
                "file_details": file_details,
            }
        )

    u085a = "rust/crates/llm/llm/src/units/u085a"
    u011b = "rust/crates/sdk/client/src/units/u011b"
    interesting_files = [
        f"{u085a}/mod.rs",
        f"{u085a}/assembler.rs",
        f"{u085a}/assistant_stream.rs",
        f"{u085a}/call_config.rs",
        f"{u085a}/content.rs",
        f"{u085a}/error.rs",
        f"{u085a}/message.rs",
        f"{u085a}/retry.rs",
        f"{u085a}/retry_policy.rs",
        f"{u085a}/runtime.rs",
        f"{u085a}/types.rs",
        f"{u011b}/README.md",
        f"{u011b}/mod.rs",
    ]
    file_comparison = {}
    for path in interesting_files:
        lane_text = blob(args.repo, LANE_REF, path)
        support_text = blob(args.repo, SUPPORT_LLM_REF, path)
        file_comparison[path] = {
            "base": blob_info(args.repo, BASE_REF, path),
            "lane_api_model": blob_info(args.repo, LANE_REF, path),
            "support_llm_typert_visible": blob_info(args.repo, SUPPORT_LLM_REF, path),
            "lane_equals_support": lane_text is not None and lane_text == support_text,
            "lane_public_symbols": public_symbols(lane_text),
            "support_public_symbols": public_symbols(support_text),
        }

    citations = {
        "lane_llm_mod_placeholder": cite(args.repo, LANE_REF, f"{u085a}/mod.rs", "Replace this placeholder"),
        "support_llm_mod_wiring": cite(args.repo, SUPPORT_LLM_REF, f"{u085a}/mod.rs", "pub mod assembler"),
        "lane_unknown_content": cite(args.repo, LANE_REF, f"{u085a}/types.rs", "Unknown(Value)"),
        "lane_unknown_finish": cite(args.repo, LANE_REF, f"{u085a}/types.rs", "Other(Value)"),
        "support_closed_content": cite(args.repo, SUPPORT_LLM_REF, f"{u085a}/types.rs", "pub enum ContentBlock"),
        "lane_raw_message_source": cite(args.repo, LANE_REF, f"{u085a}/message.rs", "pub source: Value"),
        "support_other_message_source": cite(args.repo, SUPPORT_LLM_REF, f"{u085a}/message.rs", "Other,"),
        "lane_utf16_summary": cite(args.repo, LANE_REF, f"{u085a}/message.rs", "pub fn bound_context_summary"),
        "support_char_summary": cite(args.repo, SUPPORT_LLM_REF, f"{u085a}/message.rs", "pub fn bound_context_summary"),
        "lane_fallible_blocks": cite(args.repo, LANE_REF, f"{u085a}/assembler.rs", "pub fn blocks"),
        "support_swallowing_blocks": cite(args.repo, SUPPORT_LLM_REF, f"{u085a}/assembler.rs", "unwrap_or_default"),
        "support_try_blocks": cite(args.repo, SUPPORT_LLM_REF, f"{u085a}/assembler.rs", "pub fn try_blocks"),
        "lane_retry_timer_bound": cite(args.repo, LANE_REF, f"{u085a}/retry.rs", "MAX_TIMER_DELAY_MS"),
        "support_retry_resolver": cite(args.repo, SUPPORT_LLM_REF, f"{u085a}/retry_policy.rs", "pub fn resolve_retry_policy"),
        "lane_call_controls": cite(args.repo, LANE_REF, f"{u085a}/call_config.rs", "pub struct LlmCallControls"),
        "lane_configure_call": cite(args.repo, LANE_REF, f"{u085a}/call_config.rs", "pub type ConfigureCall"),
        "support_runtime_call_config": cite(args.repo, SUPPORT_LLM_REF, f"{u085a}/runtime.rs", "pub struct LlmCallConfig"),
        "lane_context_classifier": cite(args.repo, LANE_REF, f"{u085a}/error.rs", "pub fn is_context_window_exceeded_error"),
        "support_context_classifier": cite(args.repo, SUPPORT_LLM_REF, f"{u085a}/error.rs", "pub fn is_context_window_exceeded_error"),
        "lane_attachment_access": cite(args.repo, LANE_REF, f"{u085a}/content.rs", "pub fn resolve_image_attachment_access"),
        "support_request_images": cite(args.repo, SUPPORT_LLM_REF, f"{u085a}/content.rs", "pub fn required_image_offload"),
        "lane_tool_order_sort": cite(args.repo, LANE_REF, f"{u085a}/content.rs", "baseline.sort_by"),
        "support_tool_hashmap_order": cite(args.repo, SUPPORT_LLM_REF, f"{u085a}/content.rs", "baseline = available.values"),
        "support_prepare_no_file_path": cite(args.repo, SUPPORT_LLM_REF, f"{u085a}/runtime.rs", "project_files_to_text(&options.messages, |_| None)"),
        "support_assistant_stream": cite(args.repo, SUPPORT_LLM_REF, f"{u085a}/assistant_stream.rs", "pub fn expand_assistant_stream"),
        "lane_sdk_launch": cite(args.repo, LANE_REF, f"{u011b}/mod.rs", "pub fn resolve_dsh_launch"),
        "lane_sdk_subscription": cite(args.repo, LANE_REF, f"{u011b}/mod.rs", "pub struct NotificationSubscription"),
        "oracle_content_extensibility": oracle_cite(args.oracle, "packages/llm/llm/src/types.ts", "export interface ContentBlockMap"),
        "oracle_finish_extensibility": oracle_cite(args.oracle, "packages/llm/llm/src/types.ts", "export interface FinishReasonMap"),
        "oracle_message_source_extensibility": oracle_cite(args.oracle, "packages/llm/llm/src/message.ts", "export interface MessageSourceMap"),
        "oracle_utf16_summary": oracle_cite(args.oracle, "packages/llm/llm/src/message.ts", "export function boundContextSummary"),
        "oracle_retry_resolve": oracle_cite(args.oracle, "packages/llm/llm/src/retry-policy.ts", "export function resolveRetryPolicy"),
        "oracle_call_config": oracle_cite(args.oracle, "packages/llm/llm/src/call-config.ts", "export interface LlmCallControls"),
        "oracle_runtime": oracle_cite(args.oracle, "packages/llm/llm/src/index.ts", "export class LlmRuntime"),
        "oracle_request_images": oracle_cite(args.oracle, "packages/llm/llm/src/request-images.ts", "export function requiredImageOffload"),
        "oracle_sdk_api": oracle_cite(args.oracle, "packages/sdk/client/src/api.ts", "export class DeepSeekHarness"),
        "oracle_sdk_client": oracle_cite(args.oracle, "packages/sdk/client/src/client.ts", "export class HarnessClient"),
    }

    findings = [
        {
            "id": "lane-u085a-is-unwired",
            "class": "verified_fact",
            "finding": "The lane-api-model u085a Rust files are not reachable through the unit module: its mod.rs is still the generated placeholder. The support-llm-typert mod.rs declares and re-exports its implementation modules.",
            "evidence": [citations["lane_llm_mod_placeholder"], citations["support_llm_mod_wiring"]],
        },
        {
            "id": "five-exact-u085a-paths-diverge",
            "class": "verified_fact",
            "finding": "assembler.rs, content.rs, error.rs, message.rs, and types.rs exist as changed files in both visible branches; none is byte-identical.",
            "evidence": [{"path": path, "comparison": file_comparison[path]} for path in [
                f"{u085a}/assembler.rs", f"{u085a}/content.rs", f"{u085a}/error.rs", f"{u085a}/message.rs", f"{u085a}/types.rs"
            ]],
        },
        {
            "id": "merge-extensible-vocabulary",
            "class": "verified_fact",
            "finding": "The oracle declares merge-extensible content, finish, and message-source maps. Lane preserves unknown content/finish values and raw message-source JSON; support uses closed serde representations and its MessageSource::Other drops extension payload details.",
            "evidence": [
                citations["oracle_content_extensibility"], citations["oracle_finish_extensibility"], citations["oracle_message_source_extensibility"],
                citations["lane_unknown_content"], citations["lane_unknown_finish"], citations["lane_raw_message_source"], citations["support_closed_content"], citations["support_other_message_source"],
            ],
        },
        {
            "id": "summary-length-semantics",
            "class": "verified_fact",
            "finding": "The oracle bounds summaries with JavaScript length/slice semantics (UTF-16 code units). Lane explicitly ports UTF-16-aware bounding; support counts Unicode scalar values with chars().",
            "evidence": [citations["oracle_utf16_summary"], citations["lane_utf16_summary"], citations["support_char_summary"]],
        },
        {
            "id": "assembler-error-visibility",
            "class": "verified_fact",
            "finding": "Lane keeps BlockAssembler.blocks() fallible. Support exposes try_blocks() but its blocks() converts assembly failure to an empty vector, and support message() uses blocks(), so an unknown open block can become an empty assistant message instead of an error.",
            "evidence": [citations["lane_fallible_blocks"], citations["support_swallowing_blocks"], citations["support_try_blocks"]],
        },
        {
            "id": "provider-wording-classifiers",
            "class": "verified_fact",
            "finding": "Support uses regex patterns closely matching the oracle's context/quota classifiers; lane uses broader lowercase substring heuristics. Neither Rust file implements the oracle's full AggregateError/circular-cause errorChain behavior.",
            "evidence": [oracle_cite(args.oracle, "packages/llm/llm/src/error.ts", "export function isContextWindowExceededError"), citations["lane_context_classifier"], citations["support_context_classifier"], oracle_cite(args.oracle, "packages/llm/llm/src/error.ts", "export function errorChain")],
        },
        {
            "id": "retry-policy-shape-and-bound",
            "class": "verified_fact",
            "finding": "Lane models the oracle's nested mode/backoff shape and enforces MAX_TIMER_DELAY_MS. Support uses a flattened RetryPolicyOptions shape and its resolver has no MAX_TIMER_DELAY_MS upper-bound check.",
            "evidence": [citations["oracle_retry_resolve"], citations["lane_retry_timer_bound"], citations["support_retry_resolver"]],
        },
        {
            "id": "call-config-split",
            "class": "verified_fact",
            "finding": "Lane has standalone LlmCallControls, ConfigureCall, adapter-default flags, equality helpers, and an agent-loop marker. Support has only LlmCallConfig plus equality embedded in runtime.rs and no ConfigureCall/control-selection surface.",
            "evidence": [citations["oracle_call_config"], citations["lane_call_controls"], citations["lane_configure_call"], citations["support_runtime_call_config"]],
        },
        {
            "id": "attachment-access-vs-image-budget",
            "class": "verified_fact",
            "finding": "Lane ports the attachment-store access bridge and uses attachment-crate references. Support omits that bridge but uniquely implements request-image budget helpers. Support runtime currently calls project_files_to_text with a resolver that always returns None.",
            "evidence": [citations["lane_attachment_access"], citations["oracle_request_images"], citations["support_request_images"], citations["support_prepare_no_file_path"]],
        },
        {
            "id": "tool-history-ordering",
            "class": "verified_fact",
            "finding": "Both branches diverge from oracle Map insertion ordering after a tool-history reset: lane sorts baseline tools by name; support collects them from a Rust HashMap, whose iteration order is not insertion ordered.",
            "evidence": [citations["lane_tool_order_sort"], citations["support_tool_hashmap_order"], oracle_cite(args.oracle, "packages/llm/llm/src/content.ts", "baseline = [...available.values()]")],
        },
        {
            "id": "support-broader-runtime-and-stream-coverage",
            "class": "verified_fact",
            "finding": "Support uniquely includes runtime.rs and assistant_stream.rs. Lane has no corresponding files. However support runtime.rs is a partial adapter registry/preparation layer, not the oracle's full LlmRuntime service surface.",
            "evidence": [citations["support_assistant_stream"], citations["oracle_runtime"], cite(args.repo, SUPPORT_LLM_REF, f"{u085a}/runtime.rs", "pub struct LlmAdapterRegistry")],
        },
        {
            "id": "sdk-client-lane-partial",
            "class": "verified_fact",
            "finding": "Lane sdk/client u011b implements launch resolution and notification subscription primitives, but the oracle also contains DeepSeekHarness/HarnessSession and a full HarnessClient transport surface. The lane README itself says subprocess spawn/dispose and request-correlation integration remain.",
            "evidence": [citations["lane_sdk_launch"], citations["lane_sdk_subscription"], citations["oracle_sdk_api"], citations["oracle_sdk_client"], cite(args.repo, LANE_REF, f"{u011b}/README.md", "remaining host-process seam")],
        },
    ]

    completeness_assessment = {
        "class": "inference_from_verified_evidence",
        "u085a": "support-llm-typert is the better merge base because it is wired and covers assistant streaming, adapter runtime scaffolding, provider crates, and Typert crates; lane-api-model nevertheless contains oracle-faithful vocabulary details that must be cherry-picked rather than discarded.",
        "sdk_client_u011b": "Cannot be decided from visible refs. Lane has the only visible implementation, but vm1-api-surface is the owner and its reported head/object is absent from this repository.",
    }

    merge_plan = [
        "Use support-llm-typert as the integration base for all thirteen support-llm-typert scopes; lane-api-model did not change twelve of those scopes and its u085a modules are unwired.",
        "Do not wholesale-copy lane u085a files. Reconcile symbol-level behavior into support files, prioritizing unknown/extension preservation, UTF-16 summary bounding, fallible assembly, branded cross-boundary IDs, nested retry-policy shape and timer bound, attachment access bridging, call-control configuration, and lane's tests.",
        "Keep support-only assistant_stream.rs, runtime.rs, request-image budget helpers, provider adapter crates, and Typert crates as the starting implementation; then fill the oracle LlmRuntime service gaps rather than treating runtime.rs as complete.",
        "Resolve retry implementation under the support file name retry_policy.rs; lane retry.rs and support retry_policy.rs are overlapping responsibilities with incompatible shapes.",
        "Resolve call configuration in one place: either move lane call_config.rs concepts into support runtime-adjacent modules or expose runtime.rs types through a call_config module; do not keep duplicate divergent LlmCallConfig definitions.",
        "Obtain the vm1-api-surface local commit before integrating sdk/client. Three-way compare its u011b files with lane-api-model's README.md and mod.rs. If vm1 has no fuller implementation, lane's visible partial implementation is the only available seed but remains incomplete relative to the TypeScript oracle.",
        "Integrate non-overlapping vm1-api-surface scopes only from vm1-api-surface; lane-api-model contributes nothing there.",
        "Have the orchestrator resolve Cargo.toml/Cargo.lock dependency deltas separately under the manifest ownership rules, especially llm/llm's lane dependency on dsh-attachment-attachment versus support dependencies on async-trait and regex.",
    ]

    report = {
        "generated_by": "validate_overlap.py",
        "purpose": "overlap reconciliation support for original lane api-model; read-only validation, no compilation",
        "repository": args.repo,
        "oracle_repository": args.oracle,
        "base_ref": BASE_REF,
        "refs": ref_state,
        "reported_objects": object_state,
        "ownership_snapshot": {
            "api_model_branch": api["branch"],
            "api_model_head": api["head"],
            "api_model_files_in_reassigned_support_scopes_count": api["files_in_reassigned_support_scopes_count"],
            "api_model_overlap_files_reported": api["files_in_reassigned_support_scopes"],
        },
        "scope_matrix": matrix,
        "u085a_and_sdk_file_comparison": file_comparison,
        "behavioral_findings": findings,
        "completeness_assessment": completeness_assessment,
        "merge_reconciliation_plan": merge_plan,
        "known_visibility_gaps": [
            "origin/devin/vm1-api-surface is not present in the visible repository, and the reported vm1 head object is absent.",
            "The ownership snapshot's support-llm-typert head f1af6506089df22a38506cd62a7eec43ea6aed23 is absent; analysis uses visible origin/devin/support-llm-typert instead.",
        ],
    }

    output_dir = Path(args.output_dir)
    output_dir.mkdir(parents=True, exist_ok=True)
    report_path = output_dir / "overlap_report.json"
    report_path.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")

    csv_path = output_dir / "file_matrix.csv"
    with csv_path.open("w", newline="") as handle:
        writer = csv.writer(handle)
        writer.writerow([
            "owner", "unit_id", "source_package", "target_scope", "oracle_loc",
            "lane_changed_files", "support_llm_visible_changed_files", "exact_file_intersection",
            "lane_only_changed_files", "support_only_changed_files",
        ])
        for row in matrix:
            writer.writerow([
                row["owner"], row["unit_id"], row["source_package"], row["target_scope"], row["oracle_loc"],
                ";".join(row["lane_changed_files"]),
                ";".join(row["support_llm_visible_changed_files"]),
                ";".join(row["exact_file_intersection"]),
                ";".join(row["lane_only_changed_files"]),
                ";".join(row["support_only_changed_files"]),
            ])

    print(json.dumps({"report": str(report_path), "csv": str(csv_path), "scopes": len(matrix)}, sort_keys=True))


if __name__ == "__main__":
    main()
