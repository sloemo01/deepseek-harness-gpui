#!/usr/bin/env python3
"""Read-only overlap reconciliation inventory for the plugin-apps-shell lane.

This script never mutates git state and never invokes a compiler. It compares the
visible lane branch with the ownership snapshot copied into this worktree, then
writes overlap-report.json and overlap-files.csv beside itself.
"""

from __future__ import annotations

import argparse
import csv
import json
import os
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any

DEFAULT_REPO = "/Users/devin/repos/deepseek-harness-gpui"
DEFAULT_OWNERSHIP = "/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/ownership/dsh-ownership-report.json"
DEFAULT_BASE = "origin/gpui-rust-rewrite"
DEFAULT_LANE = "origin/devin/lane-plugin-apps-shell"
SNAPSHOT_LANE_HEAD = "032efd9c1520d7f36d165b9372c0b28060f4e9ae"

SYMBOL_RE = re.compile(
    r"^\s*pub(?:\([^)]*\))?\s+(?:async\s+)?(?:fn|struct|enum|trait|const|type)\s+([A-Za-z0-9_]+)"
)


def git(repo: str, *args: str, check: bool = True) -> str:
    result = subprocess.run(
        ["git", "-C", repo, *args],
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    if check and result.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)} failed: {result.stderr.strip()}")
    return result.stdout


def git_object_exists(repo: str, object_name: str) -> bool:
    result = subprocess.run(
        ["git", "-C", repo, "cat-file", "-e", object_name],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    return result.returncode == 0


def diff_rows(repo: str, base: str, lane: str) -> tuple[list[dict[str, Any]], dict[str, dict[str, int]]]:
    name_status = git(repo, "diff", "--name-status", f"{base}..{lane}", "--", "rust").splitlines()
    rows: list[dict[str, Any]] = []
    for line in name_status:
        if not line.strip():
            continue
        parts = line.split("\t")
        status, path = parts[0], parts[-1]
        rows.append({"status": status, "file": path})

    numstat: dict[str, dict[str, int]] = {}
    for line in git(repo, "diff", "--numstat", f"{base}..{lane}", "--", "rust").splitlines():
        parts = line.split("\t")
        if len(parts) != 3:
            continue
        added, deleted, path = parts
        numstat[path] = {
            "added": int(added) if added.isdigit() else 0,
            "deleted": int(deleted) if deleted.isdigit() else 0,
        }
    return rows, numstat


def branch_file_lines(repo: str, lane: str, path: str) -> list[str] | None:
    result = subprocess.run(
        ["git", "-C", repo, "show", f"{lane}:{path}"],
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    if result.returncode != 0:
        return None
    return result.stdout.splitlines()


def public_symbols(repo: str, lane: str, path: str) -> list[dict[str, Any]]:
    lines = branch_file_lines(repo, lane, path)
    if lines is None:
        return []
    symbols = []
    for number, line in enumerate(lines, 1):
        match = SYMBOL_RE.match(line)
        if match:
            symbols.append({"symbol": match.group(1), "line": number})
    return symbols


def scope_for(path: str, entries: list[dict[str, Any]]) -> dict[str, Any] | None:
    for entry in entries:
        scope = entry["target_scope"]
        if path == scope or path.startswith(scope + "/"):
            return entry
    return None


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--repo", default=DEFAULT_REPO)
    parser.add_argument("--ownership", default=DEFAULT_OWNERSHIP)
    parser.add_argument("--base", default=DEFAULT_BASE)
    parser.add_argument("--lane", default=DEFAULT_LANE)
    parser.add_argument("--output-dir", default=str(Path(__file__).resolve().parent))
    parser.add_argument(
        "--expect-snapshot-overlap",
        action="store_true",
        help="fail if the current lane overlap differs from the stale ownership snapshot",
    )
    args = parser.parse_args()

    ownership_path = Path(args.ownership)
    report_input = json.loads(ownership_path.read_text())
    broad = next(
        lane for lane in report_input["original_broad_lanes"] if lane["lane"] == "plugin-apps-shell"
    )
    reassigned = broad["reassigned_package_entries"]
    retained = broad["retained_residual_package_entries"]
    rows, numstat = diff_rows(args.repo, args.base, args.lane)

    snapshot_files = {item["file"] for item in broad["files_in_reassigned_support_scopes"]}
    current_overlap_rows = []
    retained_rows = []
    other_rows = []
    for row in rows:
        path = row["file"]
        entry = scope_for(path, reassigned)
        stats = numstat.get(path, {"added": 0, "deleted": 0})
        enriched = {
            **row,
            **stats,
            "in_snapshot_overlap_list": path in snapshot_files,
            "public_symbols": public_symbols(args.repo, args.lane, path),
        }
        if entry is not None:
            enriched.update(
                {
                    "target_scope": entry["target_scope"],
                    "support_owner": entry["current_owner"],
                    "source_package": entry["source"],
                    "oracle_loc": entry["loc"],
                }
            )
            current_overlap_rows.append(enriched)
        elif scope_for(path, retained) is not None:
            entry = scope_for(path, retained)
            assert entry is not None
            enriched.update(
                {
                    "target_scope": entry["target_scope"],
                    "support_owner": "plugin-apps-shell (retained residual)",
                    "source_package": entry["source"],
                    "oracle_loc": entry["loc"],
                }
            )
            retained_rows.append(enriched)
        else:
            other_rows.append(enriched)

    by_scope: dict[str, dict[str, Any]] = {}
    entries_by_scope = {entry["target_scope"]: entry for entry in reassigned}
    for entry in reassigned:
        scope = entry["target_scope"]
        by_scope[scope] = {
            "target_scope": scope,
            "support_owner": entry["current_owner"],
            "source_package": entry["source"],
            "oracle_loc": entry["loc"],
            "oracle_file_count": len(entry.get("files", [])),
            "oracle_files": entry.get("files", []),
            "lane_touched_file_count": 0,
            "lane_added_lines": 0,
            "lane_deleted_lines": 0,
            "lane_files": [],
        }
    for row in current_overlap_rows:
        scope = row["target_scope"]
        item = by_scope[scope]
        item["lane_touched_file_count"] += 1
        item["lane_added_lines"] += row["added"]
        item["lane_deleted_lines"] += row["deleted"]
        item["lane_files"].append(row["file"])

    lane_head = git(args.repo, "rev-parse", args.lane).strip()
    base_head = git(args.repo, "rev-parse", args.base).strip()
    merge_base = git(args.repo, "merge-base", args.base, args.lane).strip()
    snapshot_exists = git_object_exists(args.repo, SNAPSHOT_LANE_HEAD)
    post_snapshot_commits = []
    if snapshot_exists:
        post_snapshot_commits = [
            line
            for line in git(
                args.repo,
                "log",
                "--format=%H%x09%h%x09%s",
                f"{SNAPSHOT_LANE_HEAD}..{args.lane}",
            ).splitlines()
            if line
        ]

    current_files = {row["file"] for row in current_overlap_rows}
    overlap_comparison = {
        "snapshot_report_file_count": len(snapshot_files),
        "current_lane_reassigned_scope_file_count": len(current_files),
        "current_minus_snapshot": sorted(current_files - snapshot_files),
        "snapshot_minus_current": sorted(snapshot_files - current_files),
        "matches_snapshot": current_files == snapshot_files,
    }

    output = {
        "generated_by": "overlap-plugin-apps-shell/validate_overlap.py",
        "inputs": {
            "repo": args.repo,
            "ownership": str(ownership_path),
            "base_ref": args.base,
            "lane_ref": args.lane,
        },
        "refs": {
            "base_head": base_head,
            "lane_head": lane_head,
            "merge_base": merge_base,
            "ownership_report_lane_head": broad["head"],
            "snapshot_lane_head_constant": SNAPSHOT_LANE_HEAD,
            "snapshot_lane_head_exists": snapshot_exists,
            "post_snapshot_commit_count": len(post_snapshot_commits),
            "post_snapshot_commits": post_snapshot_commits,
        },
        "ownership": {
            "lane_status_at_snapshot": broad["workflow_agent_status"],
            "reassigned_scope_count": len(reassigned),
            "retained_scope_count": len(retained),
            "reassigned_to_support_loc": broad["reassigned_to_support_loc"],
            "retained_residual_loc": broad["retained_residual_loc"],
            "snapshot_overlap_files": sorted(snapshot_files),
        },
        "totals": {
            "lane_rust_changed_file_count": len(rows),
            "lane_reassigned_scope_file_count": len(current_overlap_rows),
            "lane_retained_scope_file_count": len(retained_rows),
            "lane_other_rust_file_count": len(other_rows),
            "reassigned_scope_count": len(reassigned),
            "reassigned_scopes_touched_by_lane": sum(
                1 for item in by_scope.values() if item["lane_touched_file_count"]
            ),
            "reassigned_scopes_untouched_by_lane": sum(
                1 for item in by_scope.values() if not item["lane_touched_file_count"]
            ),
        },
        "overlap_comparison": overlap_comparison,
        "overlap_files": sorted(current_overlap_rows, key=lambda row: row["file"]),
        "retained_scope_files": sorted(retained_rows, key=lambda row: row["file"]),
        "other_rust_files": sorted(other_rows, key=lambda row: row["file"]),
        "scope_summary": [by_scope[scope] for scope in sorted(by_scope)],
    }

    outdir = Path(args.output_dir)
    outdir.mkdir(parents=True, exist_ok=True)
    json_path = outdir / "overlap-report.json"
    csv_path = outdir / "overlap-files.csv"
    json_path.write_text(json.dumps(output, indent=2, sort_keys=True) + "\n")

    with csv_path.open("w", newline="") as handle:
        writer = csv.DictWriter(
            handle,
            fieldnames=[
                "file",
                "status",
                "support_owner",
                "target_scope",
                "source_package",
                "oracle_loc",
                "added",
                "deleted",
                "in_snapshot_overlap_list",
                "symbols",
            ],
        )
        writer.writeheader()
        for row in output["overlap_files"]:
            writer.writerow(
                {
                    "file": row["file"],
                    "status": row["status"],
                    "support_owner": row["support_owner"],
                    "target_scope": row["target_scope"],
                    "source_package": row["source_package"],
                    "oracle_loc": row["oracle_loc"],
                    "added": row["added"],
                    "deleted": row["deleted"],
                    "in_snapshot_overlap_list": row["in_snapshot_overlap_list"],
                    "symbols": ";".join(
                        f"{symbol['symbol']}:{symbol['line']}" for symbol in row["public_symbols"]
                    ),
                }
            )

    print(f"wrote {json_path}")
    print(f"wrote {csv_path}")
    print(
        "overlap files: current={current} snapshot={snapshot} touched_scopes={touched}/{total}".format(
            current=len(current_files),
            snapshot=len(snapshot_files),
            touched=output["totals"]["reassigned_scopes_touched_by_lane"],
            total=len(reassigned),
        )
    )
    if args.expect_snapshot_overlap and not overlap_comparison["matches_snapshot"]:
        print("current lane overlap differs from ownership snapshot", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
