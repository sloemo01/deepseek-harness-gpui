#!/usr/bin/env python3
"""Extract UI-foundation/support overlap evidence without mutating either repository."""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import re
import subprocess
from collections import defaultdict
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

DEFAULT_REPO = Path("/Users/devin/dsh-vm3-support-output")
DEFAULT_OWNERSHIP = DEFAULT_REPO / "rust/migration/vm3-support/ownership/dsh-ownership-report.json"
DEFAULT_OUT_DIR = DEFAULT_REPO / "rust/migration/vm3-support/overlap-ui-foundation"
BASE_REF = "origin/gpui-rust-rewrite"
LANE_REF = "origin/devin/lane-ui-foundation"
DIFF_PREFIX = "rust/crates/client"

RUST_SYMBOL = re.compile(
    r"^pub(?:\([^)]*\))?\s+(?:async\s+)?(fn|struct|enum|trait|type|const|static)\s+([A-Za-z0-9_]+)"
)
TEST_SYMBOL = re.compile(r"^\s+fn\s+([A-Za-z0-9_]+)\s*\(")


def git(repo: Path, *args: str, check: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", "-C", str(repo), *args],
        check=check,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )


def git_text(repo: Path, *args: str) -> str:
    return git(repo, *args).stdout


def object_exists(repo: Path, obj: str | None) -> bool:
    if not obj:
        return False
    return git(repo, "cat-file", "-e", f"{obj}^{{commit}}", check=False).returncode == 0


def blob_at(repo: Path, ref: str, path: str) -> str | None:
    result = git(repo, "show", f"{ref}:{path}", check=False)
    if result.returncode != 0:
        return None
    return result.stdout


def sha256_text(value: str | None) -> str | None:
    if value is None:
        return None
    return hashlib.sha256(value.encode()).hexdigest()


def rust_symbols(text: str | None) -> list[dict[str, Any]]:
    if text is None:
        return []
    symbols = []
    for line_number, line in enumerate(text.splitlines(), 1):
        match = RUST_SYMBOL.match(line)
        if match:
            symbols.append(
                {"line": line_number, "kind": match.group(1), "name": match.group(2)}
            )
    return symbols


def test_symbols(text: str | None) -> list[dict[str, Any]]:
    if text is None:
        return []
    tests = []
    pending_test_attribute = False
    for line_number, line in enumerate(text.splitlines(), 1):
        stripped = line.strip()
        if stripped in {"#[test]", "#[gpui::test]"}:
            pending_test_attribute = True
            continue
        if pending_test_attribute:
            match = TEST_SYMBOL.match(line)
            if match:
                tests.append({"line": line_number, "name": match.group(1)})
                pending_test_attribute = False
            elif stripped and not stripped.startswith("#"):
                pending_test_attribute = False
    return tests


def parse_name_status(text: str) -> list[dict[str, str]]:
    rows = []
    for line in text.splitlines():
        if not line.strip():
            continue
        parts = line.split("\t")
        rows.append({"status": parts[0], "path": parts[-1]})
    return rows


def parse_numstat(text: str) -> dict[str, dict[str, int | None]]:
    stats: dict[str, dict[str, int | None]] = {}
    for line in text.splitlines():
        parts = line.split("\t")
        if len(parts) < 3:
            continue
        added, deleted, path = parts[0], parts[1], parts[-1]
        stats[path] = {
            "added": None if added == "-" else int(added),
            "deleted": None if deleted == "-" else int(deleted),
        }
    return stats


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--repo", type=Path, default=DEFAULT_REPO)
    parser.add_argument("--ownership", type=Path, default=DEFAULT_OWNERSHIP)
    parser.add_argument("--out-dir", type=Path, default=DEFAULT_OUT_DIR)
    parser.add_argument("--base-ref", default=BASE_REF)
    parser.add_argument("--lane-ref", default=LANE_REF)
    args = parser.parse_args()

    ownership = json.loads(args.ownership.read_text())
    ui_scope_rows: list[dict[str, Any]] = []
    support_lane_rows: dict[str, dict[str, Any]] = {}
    for lane in ownership["support_lanes"]:
        ui_packages = [
            package
            for package in lane.get("packages", [])
            if package.get("original_lane") == "ui-foundation"
        ]
        if not ui_packages:
            continue
        support_lane_rows[lane["lane"]] = {
            "lane": lane["lane"],
            "branch": lane.get("branch"),
            "snapshot_head": lane.get("head"),
            "snapshot_changed_file_count": lane.get("changed_file_count"),
            "snapshot_worktree": lane.get("worktree"),
            "snapshot_worktree_kind": lane.get("worktree_kind"),
            "snapshot_head_visible_in_local_object_store": object_exists(
                args.repo, lane.get("head")
            ),
        }
        for package in ui_packages:
            ui_scope_rows.append(
                {
                    "scope": package["target_scope"],
                    "support_owner": lane["lane"],
                    "source_package": package["source"],
                    "oracle_loc": package["loc"],
                    "oracle_file_count": len(package["files"]),
                    "oracle_files": package["files"],
                }
            )

    base_commit = git_text(args.repo, "rev-parse", args.base_ref).strip()
    lane_commit = git_text(args.repo, "rev-parse", args.lane_ref).strip()
    merge_base = git_text(args.repo, "merge-base", args.base_ref, args.lane_ref).strip()
    diff_range = f"{args.base_ref}...{args.lane_ref}"
    changed_rows = parse_name_status(
        git_text(args.repo, "diff", "--name-status", diff_range, "--", DIFF_PREFIX)
    )
    numstats = parse_numstat(
        git_text(args.repo, "diff", "--numstat", diff_range, "--", DIFF_PREFIX)
    )

    def owner_for(path: str) -> dict[str, str] | None:
        for row in ui_scope_rows:
            if path.startswith(row["scope"].rstrip("/") + "/"):
                return {"scope": row["scope"], "support_owner": row["support_owner"]}
        return None

    overlap_files = []
    nonoverlap_files = []
    for row in changed_rows:
        path = row["path"]
        ownership_hit = owner_for(path)
        lane_text = blob_at(args.repo, args.lane_ref, path)
        base_text = blob_at(args.repo, args.base_ref, path)
        file_row = {
            "path": path,
            "status": row["status"],
            "diff_added_lines": numstats.get(path, {}).get("added"),
            "diff_deleted_lines": numstats.get(path, {}).get("deleted"),
            "base_exists": base_text is not None,
            "lane_exists": lane_text is not None,
            "base_line_count": None if base_text is None else len(base_text.splitlines()),
            "lane_line_count": None if lane_text is None else len(lane_text.splitlines()),
            "base_sha256": sha256_text(base_text),
            "lane_sha256": sha256_text(lane_text),
            "rust_public_symbols": rust_symbols(lane_text) if path.endswith(".rs") else [],
            "rust_test_functions": test_symbols(lane_text) if path.endswith(".rs") else [],
        }
        if ownership_hit:
            file_row.update(ownership_hit)
            overlap_files.append(file_row)
        else:
            nonoverlap_files.append(file_row)

    by_scope: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for file_row in overlap_files:
        by_scope[file_row["scope"]].append(file_row)

    scopes = []
    for row in sorted(ui_scope_rows, key=lambda item: (item["support_owner"], item["scope"])):
        files = sorted(by_scope.get(row["scope"], []), key=lambda item: item["path"])
        rust_line_count = sum(
            file_row["lane_line_count"] or 0
            for file_row in files
            if file_row["path"].endswith(".rs")
        )
        total_line_count = sum(file_row["lane_line_count"] or 0 for file_row in files)
        test_count = sum(len(file_row["rust_test_functions"]) for file_row in files)
        readme_path = f"{row['scope']}/README.md"
        readme_text = blob_at(args.repo, args.lane_ref, readme_path)
        scopes.append(
            {
                **row,
                "lane_changed_file_count": len(files),
                "lane_changed_rust_file_count": sum(
                    file_row["path"].endswith(".rs") for file_row in files
                ),
                "lane_total_line_count": total_line_count,
                "lane_rust_line_count": rust_line_count,
                "lane_rust_line_count_divided_by_oracle_loc": round(
                    rust_line_count / row["oracle_loc"], 4
                ),
                "lane_test_function_count": test_count,
                "lane_files": files,
                "lane_readme_text": readme_text,
                "lane_overlap_state": (
                    "lane-modifies-support-owned-scope" if files else "no-visible-lane-diff"
                ),
            }
        )

    report = {
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "method": "read-only git diff and ownership-map join; no compilation or git mutation",
        "refs": {
            "base_ref": args.base_ref,
            "base_commit": base_commit,
            "lane_ref": args.lane_ref,
            "lane_commit": lane_commit,
            "merge_base": merge_base,
            "diff_range": diff_range,
            "diff_prefix": DIFF_PREFIX,
        },
        "ownership_snapshot": {
            "generated_at": ownership.get("generated_at"),
            "caveat": ownership.get("ownership_integrity", {}).get("overlap_caveat"),
        },
        "support_lanes": sorted(support_lane_rows.values(), key=lambda item: item["lane"]),
        "summary": {
            "ui_foundation_support_scope_count": len(scopes),
            "ui_foundation_support_oracle_file_count": sum(
                row["oracle_file_count"] for row in scopes
            ),
            "ui_foundation_support_oracle_loc": sum(row["oracle_loc"] for row in scopes),
            "lane_changed_client_file_count": len(changed_rows),
            "overlap_file_count": len(overlap_files),
            "overlap_rust_file_count": sum(
                row["path"].endswith(".rs") for row in overlap_files
            ),
            "overlap_added_file_count": sum(row["status"] == "A" for row in overlap_files),
            "overlap_modified_file_count": sum(row["status"] == "M" for row in overlap_files),
            "nonoverlap_file_count": len(nonoverlap_files),
            "scopes_with_lane_overlap": sum(bool(row["lane_files"]) for row in scopes),
            "scopes_without_lane_overlap": sum(not row["lane_files"] for row in scopes),
            "lane_overlap_total_line_count": sum(
                row["lane_line_count"] or 0 for row in overlap_files
            ),
            "lane_overlap_rust_line_count": sum(
                row["lane_line_count"] or 0
                for row in overlap_files
                if row["path"].endswith(".rs")
            ),
            "lane_overlap_test_function_count": sum(
                len(row["rust_test_functions"]) for row in overlap_files
            ),
        },
        "scopes": scopes,
        "overlap_files": sorted(overlap_files, key=lambda item: item["path"]),
        "nonoverlap_lane_files": sorted(nonoverlap_files, key=lambda item: item["path"]),
    }

    args.out_dir.mkdir(parents=True, exist_ok=True)
    report_path = args.out_dir / "overlap-report.json"
    report_path.write_text(json.dumps(report, indent=2) + "\n")

    csv_path = args.out_dir / "overlap-files.csv"
    with csv_path.open("w", newline="") as handle:
        writer = csv.DictWriter(
            handle,
            fieldnames=[
                "support_owner",
                "scope",
                "status",
                "path",
                "diff_added_lines",
                "diff_deleted_lines",
                "base_line_count",
                "lane_line_count",
                "rust_public_symbol_count",
                "rust_test_function_count",
                "lane_sha256",
            ],
        )
        writer.writeheader()
        for file_row in sorted(overlap_files, key=lambda item: (item["support_owner"], item["path"])):
            writer.writerow(
                {
                    "support_owner": file_row["support_owner"],
                    "scope": file_row["scope"],
                    "status": file_row["status"],
                    "path": file_row["path"],
                    "diff_added_lines": file_row["diff_added_lines"],
                    "diff_deleted_lines": file_row["diff_deleted_lines"],
                    "base_line_count": file_row["base_line_count"],
                    "lane_line_count": file_row["lane_line_count"],
                    "rust_public_symbol_count": len(file_row["rust_public_symbols"]),
                    "rust_test_function_count": len(file_row["rust_test_functions"]),
                    "lane_sha256": file_row["lane_sha256"],
                }
            )

    scope_csv_path = args.out_dir / "scope-summary.csv"
    with scope_csv_path.open("w", newline="") as handle:
        writer = csv.DictWriter(
            handle,
            fieldnames=[
                "support_owner",
                "scope",
                "source_package",
                "oracle_loc",
                "oracle_file_count",
                "lane_changed_file_count",
                "lane_changed_rust_file_count",
                "lane_rust_line_count",
                "lane_test_function_count",
                "lane_overlap_state",
            ],
        )
        writer.writeheader()
        for scope in scopes:
            writer.writerow({key: scope[key] for key in writer.fieldnames})

    print(
        json.dumps(
            {
                "report": str(report_path),
                "csv": str(csv_path),
                "scope_csv": str(scope_csv_path),
                "summary": report["summary"],
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
