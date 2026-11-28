#!/usr/bin/env python3
"""Read-only overlap inventory for devin/lane-ui-conversation-tools.

Writes overlap-report.json and overlap-files.csv beside this script.  It never
mutates either checkout; git is used only for merge-base/diff/show/log/cat-file.
"""

from __future__ import annotations

import csv
import json
import re
import subprocess
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
OWNERSHIP = HERE.parent / "ownership"
TARGET_REPO = Path("/Users/devin/repos/deepseek-harness-gpui")
ORACLE_REPO = Path("/Users/devin/repos/deepseek-harness")
LANE_REF = "origin/devin/lane-ui-conversation-tools"
BASE_REF = "origin/main"
ORIGINAL_LANE = "ui-conversation-tools"

LOCALE_SOURCES = {
    "rust/crates/client/ui-approval/src/units/u124a": (
        "packages/client/ui-approval/src/client/locales.ts",
        "rust/crates/client/ui-approval/src/units/u124a/locales.rs",
    ),
    "rust/crates/client/ui-chat/src/units/u115a": (
        "packages/client/ui-chat/src/client/locale.ts",
        "rust/crates/client/ui-chat/src/units/u115a/locales.rs",
    ),
    "rust/crates/client/ui-conversation/src/units/u117a": (
        "packages/client/ui-conversation/src/client/locales.ts",
        "rust/crates/client/ui-conversation/src/units/u117a/locales.rs",
    ),
    "rust/crates/client/ui-message-feedback/src/units/u125c": (
        "packages/client/ui-message-feedback/src/client/locales.ts",
        "rust/crates/client/ui-message-feedback/src/units/u125c/locales.rs",
    ),
    "rust/crates/client/ui-session-panel/src/units/u126b": (
        "packages/client/ui-session-panel/src/client/locales.ts",
        "rust/crates/client/ui-session-panel/src/units/u126b/locales.rs",
    ),
    "rust/crates/client/ui-user-questions/src/units/u123a": (
        "packages/client/ui-user-questions/src/client/locales.ts",
        "rust/crates/client/ui-user-questions/src/units/u123a/locales.rs",
    ),
}


def git(*args: str, check: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", "-C", str(TARGET_REPO), *args],
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=check,
    )


def git_text(*args: str) -> str:
    return git(*args).stdout


def object_exists(revision: str) -> bool:
    return git("cat-file", "-e", revision, check=False).returncode == 0


def rust_symbols(text: str) -> list[dict[str, object]]:
    symbols: list[dict[str, object]] = []
    pattern = re.compile(
        r"^pub(?:\([^)]*\))?\s+(?:async\s+)?"
        r"(struct|enum|trait|fn|mod|const|type|use)\s+([A-Za-z0-9_]+)"
    )
    for line_number, line in enumerate(text.splitlines(), 1):
        match = pattern.match(line)
        if match:
            symbols.append(
                {
                    "kind": match.group(1),
                    "name": match.group(2),
                    "line": line_number,
                }
            )
    return symbols


def ts_locale_keys(path: Path) -> dict[str, set[str]]:
    text = path.read_text()
    result: dict[str, set[str]] = {}
    for match in re.finditer(
        r"export const (zh|en|ja|es|fr|de|ru|pt)(?:\s*:[^=]+)?\s*=\s*\{", text
    ):
        language = match.group(1)
        start = match.end()
        end = text.find("\n}", start)
        body = text[start:] if end == -1 else text[start:end]
        keys: set[str] = set()
        for key_match in re.finditer(
            r"^\s{2}(?:'([^']+)'|([A-Za-z_$][A-Za-z0-9_$]*))\s*:", body, re.M
        ):
            keys.add(key_match.group(1) or key_match.group(2))
        result[language] = keys
    return result


def rust_locale_keys(text: str) -> dict[str, set[str]]:
    result: dict[str, set[str]] = {}
    for language, key in re.findall(
        r"\(\s*\"(zh|en|ja|es|fr|de|ru|pt)\"\s*,\s*\"([^\"]+)\"\s*,",
        text,
        re.S,
    ):
        result.setdefault(language, set()).add(key)
    return result


def main() -> None:
    ownership = json.loads((OWNERSHIP / "dsh-ownership-report.json").read_text())
    original = next(
        lane for lane in ownership["original_broad_lanes"] if lane["lane"] == ORIGINAL_LANE
    )
    merge_base = git_text("merge-base", BASE_REF, LANE_REF).strip()
    lane_head = git_text("rev-parse", LANE_REF).strip()

    relevant_support: dict[str, dict[str, object]] = {}
    scope_package: dict[str, dict[str, object]] = {}
    for support in ownership["support_lanes"]:
        for package in support.get("packages", []):
            if package.get("original_lane") != ORIGINAL_LANE:
                continue
            scope = package["target_scope"]
            relevant_support[support["lane"]] = support
            scope_package[scope] = {
                "support_owner": support["lane"],
                "source_package": package["source"],
                "source_loc": package["loc"],
                "source_file_count": len(package["files"]),
                "source_files": package["files"],
                "unit_id": package.get("unit_id", ""),
                "crate": package["crate"],
            }

    diff_lines = git_text(
        "diff", "--name-status", f"{merge_base}..{LANE_REF}", "--", "rust"
    ).splitlines()
    rows: list[dict[str, object]] = []
    for diff_line in diff_lines:
        status, file_name = diff_line.split("\t", 1)
        for scope, package in scope_package.items():
            if not file_name.startswith(scope + "/"):
                continue
            try:
                content = git_text("show", f"{LANE_REF}:{file_name}")
                exists = True
            except subprocess.CalledProcessError:
                content = ""
                exists = False
            commits_text = git_text(
                "log",
                "--reverse",
                "--format=%H%x09%s",
                f"{merge_base}..{LANE_REF}",
                "--",
                file_name,
            )
            commits = [
                {"hash": line.split("\t", 1)[0], "subject": line.split("\t", 1)[1]}
                for line in commits_text.splitlines()
                if "\t" in line
            ]
            rows.append(
                {
                    "support_owner": package["support_owner"],
                    "target_scope": scope,
                    "file": file_name,
                    "diff_status": status,
                    "line_count_at_lane_head": len(content.splitlines()) if exists else 0,
                    "public_symbols_at_lane_head": rust_symbols(content),
                    "lane_commits_touching_file": commits,
                    **{k: package[k] for k in ("source_package", "source_loc", "source_file_count", "unit_id", "crate")},
                }
            )
            break

    rows.sort(key=lambda row: (str(row["support_owner"]), str(row["file"])))

    reported_files = {
        item["file"] for item in original["files_in_reassigned_support_scopes"]
    }
    current_files = {str(row["file"]) for row in rows}

    support_states = {}
    for lane, support in sorted(relevant_support.items()):
        head = support.get("head") or ""
        support_states[lane] = {
            "branch": support.get("branch"),
            "workflow_agent_status": support.get("workflow_agent_status"),
            "head": head,
            "head_object_visible_in_target_checkout": object_exists(head) if head else False,
            "changed_file_count_at_snapshot": support.get("changed_file_count"),
            "worktree_at_snapshot": support.get("worktree"),
            "assigned_ui_conversation_tools_loc": sum(
                package["loc"]
                for package in support.get("packages", [])
                if package.get("original_lane") == ORIGINAL_LANE
            ),
            "assigned_ui_conversation_tools_scopes": sorted(
                package["target_scope"]
                for package in support.get("packages", [])
                if package.get("original_lane") == ORIGINAL_LANE
            ),
        }

    scope_summaries: dict[str, dict[str, object]] = {}
    for row in rows:
        scope = str(row["target_scope"])
        summary = scope_summaries.setdefault(
            scope,
            {
                "support_owner": row["support_owner"],
                "source_package": row["source_package"],
                "source_loc": row["source_loc"],
                "source_file_count": row["source_file_count"],
                "source_files": scope_package[scope]["source_files"],
                "unit_id": row["unit_id"],
                "crate": row["crate"],
                "overlap_file_count": 0,
                "overlap_rust_line_count": 0,
                "overlap_files": [],
            },
        )
        summary["overlap_file_count"] = int(summary["overlap_file_count"]) + 1
        summary["overlap_rust_line_count"] = int(summary["overlap_rust_line_count"]) + int(
            row["line_count_at_lane_head"]
        )
        summary["overlap_files"].append(row["file"])

    locale_checks = []
    for scope, (ts_rel, rust_rel) in sorted(LOCALE_SOURCES.items()):
        ts_path = ORACLE_REPO / ts_rel
        try:
            rust_text = git_text("show", f"{LANE_REF}:{rust_rel}")
        except subprocess.CalledProcessError:
            rust_text = ""
        ts_keys = ts_locale_keys(ts_path)
        rs_keys = rust_locale_keys(rust_text)
        languages = sorted(set(ts_keys) | set(rs_keys))
        per_language = {}
        exact = True
        for language in languages:
            ts_set = ts_keys.get(language, set())
            rs_set = rs_keys.get(language, set())
            per_language[language] = {
                "typescript_key_count": len(ts_set),
                "rust_key_count": len(rs_set),
                "missing_in_rust": sorted(ts_set - rs_set),
                "extra_in_rust": sorted(rs_set - ts_set),
            }
            exact = exact and ts_set == rs_set
        locale_checks.append(
            {
                "target_scope": scope,
                "typescript_source": ts_rel,
                "rust_file": rust_rel,
                "exact_key_set_match": exact,
                "languages": per_language,
            }
        )

    report = {
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "read_only_inputs": {
            "target_repo": str(TARGET_REPO),
            "oracle_repo": str(ORACLE_REPO),
            "ownership_report": str(OWNERSHIP / "dsh-ownership-report.json"),
            "lane_ref": LANE_REF,
            "base_ref": BASE_REF,
        },
        "lane": {
            "name": ORIGINAL_LANE,
            "merge_base": merge_base,
            "head_at_collection": lane_head,
            "ownership_snapshot_head": original["head"],
            "ownership_snapshot_generated_at": ownership["generated_at"],
            "ownership_snapshot_overlap_file_count": original[
                "files_in_reassigned_support_scopes_count"
            ],
            "current_overlap_file_count": len(rows),
            "overlap_files_added_since_ownership_snapshot": sorted(current_files - reported_files),
            "overlap_files_missing_since_ownership_snapshot": sorted(reported_files - current_files),
        },
        "support_states": support_states,
        "scope_summaries": dict(sorted(scope_summaries.items())),
        "overlap_files": rows,
        "locale_key_checks": locale_checks,
        "limitations": [
            "This script inventories only files changed by the lane inside currently reassigned support target_scope directories.",
            "Rust line-count/source-LOC ratios are not completeness scores; behavior must be reviewed against the TypeScript oracle.",
            "support-ui-panels and vm2-execution-runtime head objects were not visible in this checkout at collection time, so their implementations cannot be diffed here.",
            "Locale checks compare key sets, not translated message text.",
        ],
    }

    (HERE / "overlap-report.json").write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    with (HERE / "overlap-files.csv").open("w", newline="") as handle:
        writer = csv.writer(handle)
        writer.writerow(
            [
                "support_owner",
                "target_scope",
                "file",
                "diff_status",
                "line_count_at_lane_head",
                "source_package",
                "source_loc",
                "source_file_count",
                "first_lane_commit",
                "last_lane_commit",
            ]
        )
        for row in rows:
            commits = row["lane_commits_touching_file"]
            writer.writerow(
                [
                    row["support_owner"],
                    row["target_scope"],
                    row["file"],
                    row["diff_status"],
                    row["line_count_at_lane_head"],
                    row["source_package"],
                    row["source_loc"],
                    row["source_file_count"],
                    commits[0]["hash"] if commits else "",
                    commits[-1]["hash"] if commits else "",
                ]
            )
    print(f"wrote {len(rows)} overlap rows")


if __name__ == "__main__":
    main()
