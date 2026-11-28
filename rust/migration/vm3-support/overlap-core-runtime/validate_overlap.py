#!/usr/bin/env python3
"""Read-only overlap inventory for devin/lane-core-runtime vs core-runtime support scopes.

The script uses only git read operations. It does not compile or mutate either checkout.
"""
from __future__ import annotations

import argparse
import collections
import datetime as dt
import json
import re
import subprocess
import sys
from pathlib import Path
from typing import Any

DEFAULT_TARGET = "/Users/devin/repos/deepseek-harness-gpui"
DEFAULT_ORACLE = "/Users/devin/repos/deepseek-harness"
DEFAULT_OWNERSHIP = "/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/ownership/dsh-ownership-report.json"
DEFAULT_BASE = "0d376f500048e17aebc1cd098b1e34ea8d4f93a0"
DEFAULT_REF = "origin/devin/lane-core-runtime"

PUB_RE = re.compile(r"^\s*pub\s+(?:async\s+)?(?:struct|enum|fn|const|type|trait)\s+([A-Za-z0-9_]+)", re.M)
CRATE_RE = re.compile(r"(rust/crates/[^/]+/[^/]+)/src/")
SCOPE_RE = re.compile(r"(rust/crates/[^/]+/[^/]+)/src/units/([^/]+)$")


def git(repo: str, *args: str, check: bool = True) -> str:
    cp = subprocess.run(
        ["git", "-C", repo, *args],
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    if check and cp.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)} failed: {cp.stderr.strip()}")
    return cp.stdout


def git_show(repo: str, ref: str, path: str) -> str:
    return git(repo, "show", f"{ref}:{path}")


def line_count(text: str) -> int:
    return len(text.splitlines())


def oracle_files(oracle_repo: str, files: list[str]) -> list[dict[str, Any]]:
    out = []
    for rel in files:
        p = Path(oracle_repo) / rel
        if p.exists():
            text = p.read_text(encoding="utf-8")
            out.append({"file": rel, "exists": True, "physical_lines": line_count(text)})
        else:
            out.append({"file": rel, "exists": False, "physical_lines": None})
    return out


def rust_metrics(text: str) -> dict[str, Any]:
    lines = text.splitlines()
    test_start = next((i for i, line in enumerate(lines) if "#[cfg(test)]" in line), len(lines))
    markers = {
        "todo_macro": len(re.findall(r"\btodo!\s*\(", text)),
        "unimplemented_macro": len(re.findall(r"\bunimplemented!\s*\(", text)),
        "panic_macro": len(re.findall(r"\bpanic!\s*\(", text)),
        "unwrap_calls": len(re.findall(r"\.unwrap\s*\(", text)),
        "expect_calls": len(re.findall(r"\.expect\s*\(", text)),
    }
    docs = []
    for line in lines[:12]:
        stripped = line.strip()
        if stripped.startswith("//!"):
            docs.append(stripped[3:].strip())
    return {
        "physical_lines": len(lines),
        "implementation_lines_excluding_cfg_test_tail": test_start,
        "test_tail_lines": len(lines) - test_start,
        "public_symbols": PUB_RE.findall(text),
        "markers": markers,
        "module_doc_excerpt": " ".join(docs)[:500],
    }


def collect_crate_sources(repo: str, ref: str) -> tuple[dict[str, list[str]], dict[str, str]]:
    files = git(repo, "ls-tree", "-r", "--name-only", ref, "rust").splitlines()
    rs_files = [f for f in files if f.endswith(".rs")]
    by_crate: dict[str, list[str]] = collections.defaultdict(list)
    for f in rs_files:
        m = CRATE_RE.match(f)
        if m:
            by_crate[m.group(1)].append(f)
    contents: dict[str, str] = {}
    for f in rs_files:
        try:
            contents[f] = git_show(repo, ref, f)
        except RuntimeError:
            pass
    return by_crate, contents


def integration_refs(
    scope: str,
    mod_file: str,
    by_crate: dict[str, list[str]],
    contents: dict[str, str],
) -> list[str]:
    m = SCOPE_RE.match(scope)
    if not m:
        return []
    crate, unit = m.groups()
    patterns = (f"units::{unit}", f"{unit}::")
    refs = []
    for path in by_crate.get(crate, []):
        if path == mod_file or path.endswith("/src/units/mod.rs"):
            continue
        for lineno, line in enumerate(contents.get(path, "").splitlines(), 1):
            if any(p in line for p in patterns):
                refs.append(f"{path}:{lineno}:{line.strip()[:160]}")
    return refs


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--target-repo", default=DEFAULT_TARGET)
    ap.add_argument("--oracle-repo", default=DEFAULT_ORACLE)
    ap.add_argument("--ownership", default=DEFAULT_OWNERSHIP)
    ap.add_argument("--base", default=DEFAULT_BASE)
    ap.add_argument("--ref", default=DEFAULT_REF)
    ap.add_argument("--output")
    args = ap.parse_args()

    ownership_path = Path(args.ownership)
    ownership = json.loads(ownership_path.read_text(encoding="utf-8"))
    analyzed_head = git(args.target_repo, "rev-parse", args.ref).strip()
    changed_files = git(
        args.target_repo,
        "diff",
        "--name-only",
        f"{args.base}..{args.ref}",
        "--",
        "rust",
    ).splitlines()
    changed = set(changed_files)
    by_crate, contents = collect_crate_sources(args.target_repo, args.ref)

    core_lane = next(x for x in ownership["original_broad_lanes"] if x["lane"] == "core-runtime")
    support_lane_summaries = []
    rows = []
    for support_lane in ownership["support_lanes"]:
        core_packages = [p for p in support_lane.get("packages", []) if p.get("original_lane") == "core-runtime"]
        if not core_packages:
            continue
        support_lane_summaries.append({
            "support_owner": support_lane["lane"],
            "branch": support_lane["branch"],
            "head_at_report": support_lane["head"],
            "workflow_agent_status": support_lane["workflow_agent_status"],
            "worktree_kind": support_lane["worktree_kind"],
            "core_runtime_scope_count": len(core_packages),
            "core_runtime_oracle_loc": sum(p["loc"] for p in core_packages),
        })
        for pkg in core_packages:
            scope = pkg["target_scope"]
            mod_file = f"{scope}/mod.rs"
            is_overlap = mod_file in changed
            rust = None
            refs: list[str] = []
            if is_overlap:
                text = git_show(args.target_repo, args.ref, mod_file)
                rust = rust_metrics(text)
                refs = integration_refs(scope, mod_file, by_crate, contents)
            ofiles = oracle_files(args.oracle_repo, pkg.get("files", []))
            oracle_physical = sum(x["physical_lines"] or 0 for x in ofiles)
            row = {
                "target_scope": scope,
                "unit_id": scope.rsplit("/", 1)[-1],
                "support_owner": support_lane["lane"],
                "support_branch": support_lane["branch"],
                "support_head_at_report": support_lane["head"],
                "source_package": pkg["source"],
                "crate": pkg["crate"],
                "ownership_oracle_loc": pkg["loc"],
                "oracle_physical_lines": oracle_physical,
                "oracle_files": ofiles,
                "lane_modified_unit_mod_rs": is_overlap,
                "overlap_file": mod_file if is_overlap else None,
                "same_crate_non_unit_references": refs,
                "same_crate_non_unit_reference_count": len(refs),
                "rust_unit_metrics": rust,
            }
            if rust and oracle_physical:
                row["implementation_size_ratio_heuristic"] = round(
                    rust["implementation_lines_excluding_cfg_test_tail"] / oracle_physical,
                    4,
                )
            rows.append(row)

    overlaps = [r for r in rows if r["lane_modified_unit_mod_rs"]]
    nonoverlaps = [r for r in rows if not r["lane_modified_unit_mod_rs"]]
    manifest_changes = [
        f for f in changed_files
        if f.endswith("/Cargo.toml") and any(f.startswith(r["target_scope"].split("/src/units/")[0] + "/") for r in overlaps)
    ]
    result = {
        "generated_at": dt.datetime.now(dt.UTC).isoformat(),
        "method": "read-only git diff/show/ls-tree plus oracle file line counts; no compilation or mutation",
        "inputs": {
            "ownership_report": str(ownership_path),
            "target_repo": args.target_repo,
            "oracle_repo": args.oracle_repo,
            "base": args.base,
            "ref": args.ref,
        },
        "core_runtime_branch": {
            "report_head_in_ownership_snapshot": core_lane["head"],
            "analyzed_head": analyzed_head,
            "head_advanced_since_ownership_snapshot": analyzed_head != core_lane["head"],
            "report_changed_file_count": core_lane["changed_file_count"],
            "analyzed_rust_changed_file_count": len(changed_files),
        },
        "support_lane_summaries": support_lane_summaries,
        "summary": {
            "core_runtime_support_scope_count": len(rows),
            "core_runtime_support_oracle_loc": sum(r["ownership_oracle_loc"] for r in rows),
            "overlap_scope_count": len(overlaps),
            "overlap_oracle_loc": sum(r["ownership_oracle_loc"] for r in overlaps),
            "nonoverlap_scope_count": len(nonoverlaps),
            "nonoverlap_oracle_loc": sum(r["ownership_oracle_loc"] for r in nonoverlaps),
            "overlap_scopes_with_zero_same_crate_non_unit_references": sum(
                1 for r in overlaps if r["same_crate_non_unit_reference_count"] == 0
            ),
            "overlap_manifest_files_changed_by_lane": manifest_changes,
            "ownership_file_changed_by_lane": "rust/migration/lanes.json" in changed,
        },
        "scopes": rows,
    }
    encoded = json.dumps(result, indent=2, sort_keys=True) + "\n"
    if args.output:
        Path(args.output).write_text(encoded, encoding="utf-8")
    else:
        print(encoded, end="")
    print(
        "overlap scopes {overlap}/{total}; zero same-crate refs {zero}; lane head {head}".format(
            overlap=len(overlaps),
            total=len(rows),
            zero=result["summary"]["overlap_scopes_with_zero_same_crate_non_unit_references"],
            head=analyzed_head[:12],
        ),
        file=sys.stderr,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
