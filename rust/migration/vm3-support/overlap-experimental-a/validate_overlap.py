#!/usr/bin/env python3
"""Read-only validation for the experimental-a overlap reconciliation report.

The script intentionally performs no builds and no git mutations. It validates
that the machine-readable report still matches the ownership snapshot and the
visible lane diff on this VM.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
OWNERSHIP = HERE.parent / "ownership"
TARGET_REPO = Path("/Users/devin/repos/deepseek-harness-gpui")
LANE_REF = "refs/remotes/origin/devin/lane-experimental-a"
BASE_REF = "origin/main"


def git_text(*args: str) -> str:
    return subprocess.check_output(["git", "-C", str(TARGET_REPO), *args], text=True)


def git_lines(*args: str) -> list[str]:
    return git_text(*args).splitlines()


def lane_file(path: str) -> str:
    return git_text("show", f"{LANE_REF}:{path}")


def flattened_rust_extensions(text: str) -> list[str]:
    body = text.split("pub const CODE_HIGHLIGHT_EXTENSIONS: &[&str] = &[", 1)[1].split("];", 1)[0]
    return re.findall(r'^    "([^"]+)",$', body, re.M)


def flattened_ts_extensions(text: str) -> list[str]:
    body = text.split("const LANGUAGE_EXTENSIONS", 1)[1].split("}\n\n/**", 1)[0]
    result: list[str] = []
    for array in re.findall(r":\s*\[([^\]]+)\]", body):
        result.extend(re.findall(r"'([^']+)'", array))
    return result


def main() -> int:
    ownership_report = json.loads((OWNERSHIP / "dsh-ownership-report.json").read_text())
    overlap_report = json.loads((HERE / "overlap-report.json").read_text())
    oracle_repo = Path("/Users/devin/repos/deepseek-harness")
    lane = next(item for item in ownership_report["original_broad_lanes"] if item["lane"] == "experimental-a")

    diff = git_lines("diff", "--name-only", f"{BASE_REF}...{LANE_REF}", "--", "rust")
    overlap_files = [item["file"] for item in overlap_report["overlap_files"]]
    ownership_files = [item["file"] for item in lane["files_in_reassigned_support_scopes"]]

    checks: list[dict[str, object]] = []

    def check(name: str, ok: bool, detail: object) -> None:
        checks.append({"name": name, "ok": ok, "detail": detail})

    check(
        "exact-overlap-files-match-ownership",
        sorted(overlap_files) == sorted(ownership_files),
        {"report_count": len(overlap_files), "ownership_count": len(ownership_files)},
    )
    check(
        "overlap-files-are-modified-in-lane-diff",
        all(path in diff for path in overlap_files),
        {"missing_from_diff": [path for path in overlap_files if path not in diff]},
    )

    summary = overlap_report["verified_summary"]
    entries = lane["reassigned_package_entries"]
    overlap_scopes = {item["scope"] for item in lane["files_in_reassigned_support_scopes"]}
    untouched = [item for item in entries if item["target_scope"] not in overlap_scopes]
    check(
        "reassigned-scope-counts",
        len(entries) == 45
        and len(overlap_scopes) == 14
        and len(untouched) == 31
        and summary["untouched_reassigned_loc"] == sum(item["loc"] for item in untouched),
        {"entries": len(entries), "overlap_scopes": len(overlap_scopes), "untouched": len(untouched)},
    )

    webworker_lane = "rust/crates/experimental/webworker-runtime/src/units/u052c/mod.rs"
    webworker_scope = "rust/crates/experimental/webworker-runtime/src/units/u052b/mod.rs"
    check(
        "webworker-implementation-is-misscoped",
        webworker_lane in diff and webworker_scope not in diff,
        {"u052c_in_diff": webworker_lane in diff, "u052b_in_diff": webworker_scope in diff},
    )

    rust_lang = lane_file("rust/crates/util/code-language/src/units/u073c/mod.rs")
    ts_lang = (oracle_repo / "packages/util/code-language/src/index.ts").read_text()
    rust_ext = flattened_rust_extensions(rust_lang)
    ts_ext = flattened_ts_extensions(ts_lang)
    check(
        "code-language-extension-table-exact",
        rust_ext == ts_ext and len(rust_ext) == 115,
        {"rust_count": len(rust_ext), "ts_count": len(ts_ext)},
    )

    timeline = lane_file("rust/crates/experimental/timeline/src/units/u053a/mod.rs")
    check(
        "timeline-cross-unit-and-ordering-evidence-present",
        "pub fn patch_tasks" in timeline and "BTreeMap" in timeline,
        {"contains_patch_tasks": "pub fn patch_tasks" in timeline, "contains_btreemap": "BTreeMap" in timeline},
    )

    file_drag = lane_file("rust/crates/util/file-drag/src/units/u067c/mod.rs")
    check(
        "file-drag-dotful-comparison-evidence-present",
        'let suffix = format!(".{}", suffix.to_ascii_lowercase());' in file_drag,
        {"pattern_found": 'let suffix = format!(".{}", suffix.to_ascii_lowercase());' in file_drag},
    )

    failed = [item for item in checks if not item["ok"]]
    print(json.dumps({"ok": not failed, "checks": checks}, indent=2))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
