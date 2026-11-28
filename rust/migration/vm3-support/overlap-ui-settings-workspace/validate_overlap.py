#!/usr/bin/env python3
"""Read-only overlap audit for devin/lane-ui-settings-workspace.

The script uses only git read operations plus reads of the copied ownership
report and the TypeScript oracle checkout. It regenerates overlap-report.json,
overlap-files.csv, and locale-key-mismatches.csv in this directory.
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import re
import subprocess
from collections import Counter, defaultdict
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

DEFAULT_REPO = Path("/Users/devin/dsh-vm3-support-output")
DEFAULT_OWNERSHIP = DEFAULT_REPO / "rust/migration/vm3-support/ownership/dsh-ownership-report.json"
DEFAULT_ORACLE = Path("/Users/devin/repos/deepseek-harness")
DEFAULT_OUT_DIR = DEFAULT_REPO / "rust/migration/vm3-support/overlap-ui-settings-workspace"
BASE_REF = "origin/gpui-rust-rewrite"
LANE_REF = "origin/devin/lane-ui-settings-workspace"
ORIGINAL_LANE = "ui-settings-workspace"

RUST_SYMBOL = re.compile(
    r"^pub(?:\([^)]*\))?\s+(?:async\s+)?(fn|struct|enum|trait|type|const|static)\s+([A-Za-z0-9_]+)"
)
TEST_SYMBOL = re.compile(r"^\s+fn\s+([A-Za-z0-9_]+)\s*\(")
DIRECT_LOCALE_USE = re.compile(r"\b(copy|t_fmt|t)\(\s*locale\s*,\s*\"([^\"]+)\"")
INDIRECT_CHANNEL_KEY = re.compile(r"DesktopUpdateChannel::(?:Stable|Nightly),\s*\n\s*\"([^\"]+)\"")

# Curated from files cited in each evidence string. These are facts about the
# lane implementation and oracle surface, not recommendations to copy code.
ASSESSMENTS: dict[str, list[dict[str, str]]] = {
    "rust/crates/client/ui-settings-general/src/units/u158a": [
        {
            "kind": "defect",
            "fact": "render_general_section unconditionally requests missing locale key developerTools.label; copy() uses expect(), so rendering the General section panics before any optional rows.",
            "lane_evidence": "rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:44-47,488; rust/crates/client/ui-settings-general/src/units/u158a/locales.rs:528-594",
            "oracle_evidence": "packages/client/ui-settings-general/src/client/locales.ts:51-53 uses developerTools.title/error/description",
        },
        {
            "kind": "divergent-behavior",
            "fact": "The lane desktop-channel row is a two-pill selector without the oracle's title/description, unavailable/read-error states, busy menu affordance, or shell-level result toast.",
            "lane_evidence": "rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:506-568",
            "oracle_evidence": "packages/client/ui-settings-general/src/client/DesktopChannelRow.tsx:18-48,56-86",
        },
        {
            "kind": "incomplete",
            "fact": "The lane has pure trigger/modal/section/prompt renderers and local state machines, but the package-scope oracle also wires slots, settings.section factory, desktop update/channel bridges, settings-document synchronization, shortcut command registration, onboarding, and release overlay registration.",
            "lane_evidence": "rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:92-426,430-597,600-681; rust/crates/client/ui-settings-general/src/units/u158a/stores.rs:6-320",
            "oracle_evidence": "packages/client/ui-settings-general/src/client/index.ts:78-288; packages/client/ui-settings-general/src/client/SettingsRoot.tsx:59-281",
        },
        {
            "kind": "incomplete",
            "fact": "The lane Host release prompt does not render the service/page version-or-commit transition grid; it only renders generic body text and two buttons.",
            "lane_evidence": "rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:599-681",
            "oracle_evidence": "packages/client/ui-settings-general/src/client/HostReleasePrompt.tsx:60-89",
        },
    ],
    "rust/crates/client/ui-workspace/src/units/u163a": [
        {
            "kind": "incomplete",
            "fact": "The lane implements only a workspace-grouped list sorted pinned-then-updated with a boolean archived filter. The oracle derives workspace/workspace-tree/flat groupings, manual order reconciliation, a three-state archived filter, pending interaction statuses, and local/search-result projections.",
            "lane_evidence": "rust/crates/client/ui-workspace/src/units/u163a/mod.rs:95-145",
            "oracle_evidence": "packages/client/ui-workspace/src/client/tree.ts:176-227,437-646; packages/client/ui-workspace/src/client/stores.ts:17-133",
        },
        {
            "kind": "incomplete",
            "fact": "The lane browser is a compact static tree/picker. It has no visible session search field or result mode, no group/order menu, no manual drag ordering, no workspace rename/delete dialogs, no context-menu registration, and no workspace shortcut controller.",
            "lane_evidence": "rust/crates/client/ui-workspace/src/units/u163a/mod.rs:191-523,525-664",
            "oracle_evidence": "packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx:142-248,314-906; packages/client/ui-workspace/src/client/rows/WorkspaceDialogs.tsx:10-133; packages/client/ui-workspace/src/client/shortcuts.ts:32-146",
        },
        {
            "kind": "divergent-behavior",
            "fact": "The lane archive dialog shows only a title and the session title; the oracle describes the stop-and-archive consequence, lists active turn/subagent/job/schedule/other work, exposes pending/error states, and uses the archive-specific action copy.",
            "lane_evidence": "rust/crates/client/ui-workspace/src/units/u163a/mod.rs:666-756",
            "oracle_evidence": "packages/client/ui-workspace/src/client/session-actions/ArchiveSession.tsx:48-141",
        },
        {
            "kind": "defect",
            "fact": "Seven unique lane locale keys (eight lookup sites) are absent from the lane's own workspace dictionary; because t() falls back to an empty string, those labels render blank in this implementation.",
            "lane_evidence": "rust/crates/client/ui-workspace/src/units/u163a/mod.rs:23-27,203-235,250-256,568-572,697-752; locale-key-mismatches.csv",
            "oracle_evidence": "packages/client/ui-workspace/src/client/locales.ts:8-137",
        },
    ],
    "rust/crates/client/ui-sidebar-documentpreview/src/units/u164a": [
        {
            "kind": "incomplete",
            "fact": "The lane is a single extension-sniffing text/state renderer. The oracle is a registry of specialized text, code, Markdown, HTML, image, PDF, Excel, and Office preview bodies with paging, zoom, resource loading, and caches.",
            "lane_evidence": "rust/crates/client/ui-sidebar-documentpreview/src/units/u164a/mod.rs:29-66,106-296",
            "oracle_evidence": "packages/client/ui-sidebar-documentpreview/src/client/document/registry.ts:9-133; packages/client/ui-sidebar-documentpreview/src/client/TextPreview.tsx:67; packages/client/ui-sidebar-documentpreview/src/client/markdown/MarkdownBody.tsx:34; packages/client/ui-sidebar-documentpreview/src/client/html/HtmlBody.tsx:76; packages/client/ui-sidebar-documentpreview/src/client/image/ImageBody.tsx:65; packages/client/ui-sidebar-documentpreview/src/client/pdf/pdf.tsx:45; packages/client/ui-sidebar-documentpreview/src/client/excel/excel.tsx:21; packages/client/ui-sidebar-documentpreview/src/client/office/cache.ts:34",
        },
        {
            "kind": "incomplete",
            "fact": "Text rendering is capped at the first 500 lines and does not use the oracle's page loader, line scrolling/marking, or text-store lifecycle.",
            "lane_evidence": "rust/crates/client/ui-sidebar-documentpreview/src/units/u164a/mod.rs:267-287",
            "oracle_evidence": "packages/client/ui-sidebar-documentpreview/src/client/TextPreview.tsx:67-450; packages/client/ui-sidebar-documentpreview/src/client/store.ts:27-268; packages/client/ui-sidebar-documentpreview/src/client/rpc.ts:80-93",
        },
        {
            "kind": "incomplete",
            "fact": "The lane locale file carries only the 22 root document-preview keys; the oracle package has 64 keys when feature dictionaries for code, Excel, HTML, image, Markdown, Office, PDF, and zoom are included.",
            "lane_evidence": "rust/crates/client/ui-sidebar-documentpreview/src/units/u164a/locales.rs:1-243",
            "oracle_evidence": "packages/client/ui-sidebar-documentpreview/src/client/*/locales.ts; overlap-report.json locale_key_comparison",
        },
        {
            "kind": "defect",
            "fact": "The Markdown/HTML Source/Preview toggle labels are hardcoded English rather than localized.",
            "lane_evidence": "rust/crates/client/ui-sidebar-documentpreview/src/units/u164a/mod.rs:120-145",
            "oracle_evidence": "packages/client/ui-sidebar-documentpreview/src/client/locales.ts and feature locale files",
        },
    ],
    "rust/crates/client/ui-sidebar-right/src/units/u161a": [
        {
            "kind": "incomplete",
            "fact": "The lane implements a simplified glob registry and open/close/split state machine. The oracle also has canOpen-aware claims, per-session controller adoption, destination/float placement and replacement, close handlers, focus continuity, flash, persistence, shortcuts, tab inventory/domain, and guide pins.",
            "lane_evidence": "rust/crates/client/ui-sidebar-right/src/units/u161a/mod.rs:86-211,226-466",
            "oracle_evidence": "packages/client/ui-sidebar-right/src/client/tab-registry.ts:229-414; packages/client/ui-sidebar-right/src/client/service.ts:93-240; packages/client/ui-sidebar-right/src/client/stores.ts:325-523; packages/client/ui-sidebar-right/src/client/persistence.ts:77-100; packages/client/ui-sidebar-right/src/client/focus.ts:73-137; packages/client/ui-sidebar-right/src/client/shortcuts.ts:17-100; packages/client/ui-sidebar-right/src/client/tabs/guide/guide-pins.ts:35-45",
        },
        {
            "kind": "incomplete",
            "fact": "Floating panes are only data fields in the lane (PaneState.floating and SurfaceState.floats); no action or placement operation creates, moves, docks, or closes a float.",
            "lane_evidence": "rust/crates/client/ui-sidebar-right/src/units/u161a/mod.rs:234-252,454-464",
            "oracle_evidence": "packages/client/ui-sidebar-right/src/client/service.ts:148-202; packages/client/ui-sidebar-right/src/client/stores.ts:175-523",
        },
        {
            "kind": "defect",
            "fact": "The lane requests missing keys expand and guide.title. The visible guide title therefore resolves to an empty string through t(); the correct oracle keys are chrome.expand* and tab.guide.title.",
            "lane_evidence": "rust/crates/client/ui-sidebar-right/src/units/u161a/mod.rs:30-34,468-491,493-610,820-830; locale-key-mismatches.csv",
            "oracle_evidence": "packages/client/ui-sidebar-right/src/client/locales.ts:10-43",
        },
    ],
    "rust/crates/client/ui-sidebar-files/src/units/u162a": [
        {
            "kind": "incomplete",
            "fact": "The lane keeps one in-memory tree and result list. The oracle has a multi-pane store, path location helpers, remote list/watch/search faces, file type/openability registry, navigator geometry, keyboard navigation, search-settings editing, and search-tree match ranges.",
            "lane_evidence": "rust/crates/client/ui-sidebar-files/src/units/u162a/mod.rs:95-218,253-591",
            "oracle_evidence": "packages/client/ui-sidebar-files/src/client/store.ts:210-478; packages/client/ui-sidebar-files/src/client/face.ts:1-960; packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:100-431; packages/client/ui-sidebar-files/src/client/FileTree.tsx:160-318; packages/client/ui-sidebar-files/src/client/search-workspace.ts:65-67; packages/client/ui-sidebar-files/src/client/search-tree.ts:34-74",
        },
        {
            "kind": "divergent-behavior",
            "fact": "The lane never renders a search input; it only switches presentation when state.search.query was already nonempty. It also hardcodes the settings labels '.gitignore' and 'Hidden files' despite locale keys for those settings.",
            "lane_evidence": "rust/crates/client/ui-sidebar-files/src/units/u162a/mod.rs:346-508",
            "oracle_evidence": "packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:120-431; packages/client/ui-sidebar-files/src/client/locales.ts",
        },
        {
            "kind": "defect",
            "fact": "The lane requests missing key navigator.toggle while the dictionary owns navigator.show and navigator.hide.",
            "lane_evidence": "rust/crates/client/ui-sidebar-files/src/units/u162a/mod.rs:222-251; locale-key-mismatches.csv",
            "oracle_evidence": "packages/client/ui-sidebar-files/src/client/locales.ts",
        },
    ],
    "rust/crates/client/ui-sidebar-browser/src/units/u169b": [
        {
            "kind": "incomplete",
            "fact": "The lane browser is a toolbar plus a placeholder icon/resolution stage. It does not implement URL parsing/entry, persistent navigation history, BrowserController state, iframe/Electron presentation, sandbox policy controls, restore state, or load-failure mapping.",
            "lane_evidence": "rust/crates/client/ui-sidebar-browser/src/units/u169b/mod.rs:29-79,81-264",
            "oracle_evidence": "packages/client/ui-sidebar-browser/src/client/browser/url.ts:25-45; packages/client/ui-sidebar-browser/src/client/browser/BrowserNavigation.ts:12-143; packages/client/ui-sidebar-browser/src/client/browser/BrowserController.ts:32-267; packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:47-133; packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts:17-271",
        },
        {
            "kind": "divergent-behavior",
            "fact": "The lane invents an interactive_control takeover toggle. The oracle browser surface instead exposes navigation, external-open, restore, and sandbox-disable/enable behavior.",
            "lane_evidence": "rust/crates/client/ui-sidebar-browser/src/units/u169b/mod.rs:35-79,206-233",
            "oracle_evidence": "packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:23-133; packages/client/ui-sidebar-browser/src/client/locales.ts:2-26",
        },
        {
            "kind": "defect",
            "fact": "The takeover labels use missing keys control.release and control.take, so they render as empty strings through t().",
            "lane_evidence": "rust/crates/client/ui-sidebar-browser/src/units/u169b/mod.rs:23-27,225-232; locale-key-mismatches.csv",
            "oracle_evidence": "packages/client/ui-sidebar-browser/src/client/locales.ts:2-26",
        },
    ],
    "rust/crates/client/ui-sidebar-terminal/src/units/u168c": [
        {
            "kind": "incomplete",
            "fact": "The lane terminal is a plain ANSI-stripped scrollback projection with clear/restart/kill actions. It has no terminal emulator surface, keyboard/input path, fit/resize integration, cursor contrast handling, theme adapter, shell creation/recovery/cleanup flow, or webTerminals service lifecycle.",
            "lane_evidence": "rust/crates/client/ui-sidebar-terminal/src/units/u168c/mod.rs:29-115,117-274",
            "oracle_evidence": "packages/client/ui-sidebar-terminal/src/client/terminal.tsx:24-200; packages/client/ui-sidebar-terminal/src/client/terminal-theme.ts:9-104; packages/client/ui-sidebar-terminal/src/client/terminal-cursor.ts:13-61; packages/client/ui-sidebar-terminal/src/client/index.ts:24-172",
        },
        {
            "kind": "incomplete",
            "fact": "Only the last 200 stored lines are rendered even though the default scrollback limit is 5000, and no viewport scrolling behavior is wired to the supplied ScrollHandle.",
            "lane_evidence": "rust/crates/client/ui-sidebar-terminal/src/units/u168c/mod.rs:21,117-123,249-266",
            "oracle_evidence": "packages/client/ui-sidebar-terminal/src/client/terminal.tsx:83-200",
        },
        {
            "kind": "defect",
            "fact": "The lane requests missing keys status.connecting, status.running, and status.disconnected; the oracle/lane dictionaries own unprefixed connecting/disconnected and have no status.running key, so those status labels render blank through t().",
            "lane_evidence": "rust/crates/client/ui-sidebar-terminal/src/units/u168c/mod.rs:23-27,129-144; rust/crates/client/ui-sidebar-terminal/src/units/u168c/locales.rs:5-38; locale-key-mismatches.csv",
            "oracle_evidence": "packages/client/ui-sidebar-terminal/src/client/locales.ts:11-28",
        },
    ],
}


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
    return result.stdout if result.returncode == 0 else None


def sha256_text(value: str | None) -> str | None:
    return None if value is None else hashlib.sha256(value.encode()).hexdigest()


def rust_symbols(text: str | None) -> list[dict[str, Any]]:
    if text is None:
        return []
    symbols = []
    for line_number, line in enumerate(text.splitlines(), 1):
        match = RUST_SYMBOL.match(line)
        if match:
            symbols.append({"line": line_number, "kind": match.group(1), "name": match.group(2)})
    return symbols


def test_symbols(text: str | None) -> list[dict[str, Any]]:
    if text is None:
        return []
    tests = []
    pending = False
    for line_number, line in enumerate(text.splitlines(), 1):
        stripped = line.strip()
        if stripped in {"#[test]", "#[gpui::test]"}:
            pending = True
            continue
        if pending:
            match = TEST_SYMBOL.match(line)
            if match:
                tests.append({"line": line_number, "name": match.group(1)})
                pending = False
            elif stripped and not stripped.startswith("#"):
                pending = False
    return tests


def rust_locale_keys(text: str | None) -> list[str]:
    if text is None:
        return []
    match = re.search(r"pub\s+const\s+KEYS\s*:\s*\[[^\]]+\]\s*=\s*\[(.*?)\n\];", text, re.S)
    if not match:
        return []
    return re.findall(r'"([^"]+)"', match.group(1))


def locale_uses(text: str | None) -> list[dict[str, Any]]:
    if text is None:
        return []
    rows: list[dict[str, Any]] = []
    for line_number, line in enumerate(text.splitlines(), 1):
        match = DIRECT_LOCALE_USE.search(line)
        if match:
            rows.append({
                "line": line_number,
                "function": match.group(1),
                "key": match.group(2),
                "extraction": "direct",
            })
    for match in INDIRECT_CHANNEL_KEY.finditer(text):
        rows.append({
            "line": text[: match.start(1)].count("\n") + 1,
            "function": "copy-via-label_key",
            "key": match.group(1),
            "extraction": "indirect-dataflow",
        })
    return sorted(rows, key=lambda row: (row["line"], row["key"]))


def oracle_locale_keys(oracle_root: Path, oracle_files: list[str]) -> dict[str, Any]:
    keys: set[str] = set()
    files: list[dict[str, Any]] = []
    missing_files: list[str] = []
    for rel in oracle_files:
        if not rel.endswith("locales.ts"):
            continue
        path = oracle_root / rel
        if not path.exists():
            missing_files.append(rel)
            continue
        text = path.read_text(errors="replace")
        # Most dictionaries use zh as the keyset source; zoom uses zoomZh.
        match = re.search(r"export\s+const\s+(?:zh|zoomZh)\s*=\s*\{(.*?)\n\}\s+(?:satisfies|as\s+const)", text, re.S)
        file_keys: set[str] = set()
        if match:
            body = match.group(1)
            file_keys.update(re.findall(r"(?:^|,)\s*'([^']+)'\s*:", body, re.M))
            file_keys.update(re.findall(r"(?:^|,)\s*([A-Za-z_$][\w$]*)\s*:", body, re.M))
        keys.update(file_keys)
        files.append({"path": rel, "key_count": len(file_keys), "keys": sorted(file_keys)})
    return {"union_keys": sorted(keys), "files": files, "missing_files": missing_files}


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


def first_branch_commits(repo: Path, rev_range: str) -> dict[str, dict[str, str]]:
    log = git_text(repo, "log", "--reverse", "--format=%H%x00%cI%x00%s", "--name-only", rev_range)
    result: dict[str, dict[str, str]] = {}
    current: tuple[str, str, str] | None = None
    for line in log.splitlines():
        if "\x00" in line:
            commit, date, subject = line.split("\x00", 2)
            current = (commit, date, subject)
        elif line.strip() and current and line.strip() not in result:
            result[line.strip()] = {"commit": current[0], "date": current[1], "subject": current[2]}
    return result


def commit_info(repo: Path, ref: str) -> dict[str, str]:
    out = git_text(repo, "show", "-s", "--format=%H%x00%cI%x00%s", ref).strip()
    commit, date, subject = out.split("\x00", 2)
    return {"commit": commit, "date": date, "subject": subject}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--repo", type=Path, default=DEFAULT_REPO)
    parser.add_argument("--ownership", type=Path, default=DEFAULT_OWNERSHIP)
    parser.add_argument("--oracle", type=Path, default=DEFAULT_ORACLE)
    parser.add_argument("--out-dir", type=Path, default=DEFAULT_OUT_DIR)
    parser.add_argument("--base-ref", default=BASE_REF)
    parser.add_argument("--lane-ref", default=LANE_REF)
    args = parser.parse_args()

    args.out_dir.mkdir(parents=True, exist_ok=True)
    ownership = json.loads(args.ownership.read_text())

    support_rows: dict[str, dict[str, Any]] = {}
    scope_rows: list[dict[str, Any]] = []
    for lane in ownership["support_lanes"]:
        packages = [p for p in lane.get("packages", []) if p.get("original_lane") == ORIGINAL_LANE]
        if not packages:
            continue
        support_rows[lane["lane"]] = {
            "lane": lane["lane"],
            "branch": lane.get("branch"),
            "snapshot_head": lane.get("head"),
            "snapshot_changed_file_count": lane.get("changed_file_count"),
            "snapshot_status": lane.get("workflow_agent_status"),
            "snapshot_worktree": lane.get("worktree"),
            "snapshot_worktree_kind": lane.get("worktree_kind"),
            "snapshot_head_visible_in_local_object_store": object_exists(args.repo, lane.get("head")),
        }
        for package in packages:
            scope_rows.append({
                "scope": package["target_scope"],
                "support_owner": lane["lane"],
                "source_package": package["source"],
                "unit_id": package.get("unit_id") or package["target_scope"].rstrip("/").rsplit("/", 1)[-1],
                "oracle_loc": package["loc"],
                "oracle_file_count": len(package["files"]),
                "oracle_files": package["files"],
            })

    flat_scopes = ownership["flat_scope_ownership"]
    base_commit = git_text(args.repo, "rev-parse", args.base_ref).strip()
    lane_commit = git_text(args.repo, "rev-parse", args.lane_ref).strip()
    merge_base = git_text(args.repo, "merge-base", args.base_ref, args.lane_ref).strip()
    diff_range = f"{args.base_ref}...{args.lane_ref}"
    rev_range = f"{args.base_ref}..{args.lane_ref}"
    changed_rows = parse_name_status(git_text(args.repo, "diff", "--name-status", diff_range, "--", "rust/crates/client"))
    numstats = parse_numstat(git_text(args.repo, "diff", "--numstat", diff_range, "--", "rust/crates/client"))
    first_commits = first_branch_commits(args.repo, rev_range)

    def owner_for(path: str) -> dict[str, str] | None:
        for row in scope_rows:
            if path.startswith(row["scope"].rstrip("/") + "/"):
                return {"scope": row["scope"], "support_owner": row["support_owner"]}
        return None

    def flat_owner_for(path: str) -> dict[str, Any] | None:
        for row in flat_scopes:
            if path.startswith(row["target_scope"].rstrip("/") + "/"):
                return row
        return None

    overlap_files: list[dict[str, Any]] = []
    all_changed_files: list[dict[str, Any]] = []
    classification = Counter()
    for row in changed_rows:
        path = row["path"]
        lane_text = blob_at(args.repo, args.lane_ref, path)
        base_text = blob_at(args.repo, args.base_ref, path)
        flat = flat_owner_for(path)
        key = (flat.get("status"), flat.get("owner")) if flat else ("unknown", "unknown")
        classification[key] += 1
        file_row = {
            "path": path,
            "status": row["status"],
            "scope": "/".join(path.split("/")[:-1]),
            "ownership_status": key[0],
            "ownership_owner": key[1],
            "diff_added_lines": numstats.get(path, {}).get("added"),
            "diff_deleted_lines": numstats.get(path, {}).get("deleted"),
            "base_exists": base_text is not None,
            "lane_exists": lane_text is not None,
            "base_line_count": None if base_text is None else len(base_text.splitlines()),
            "lane_line_count": None if lane_text is None else len(lane_text.splitlines()),
            "base_sha256": sha256_text(base_text),
            "lane_sha256": sha256_text(lane_text),
            "first_branch_commit": first_commits.get(path),
            "rust_public_symbols": rust_symbols(lane_text) if path.endswith(".rs") else [],
            "rust_test_functions": test_symbols(lane_text) if path.endswith(".rs") else [],
        }
        overlap = owner_for(path)
        if overlap:
            file_row.update(overlap)
            overlap_files.append(file_row)
        all_changed_files.append(file_row)

    by_scope: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for file_row in overlap_files:
        by_scope[file_row["scope"]].append(file_row)

    locale_mismatches: list[dict[str, Any]] = []
    scopes = []
    for row in sorted(scope_rows, key=lambda item: (item["support_owner"], item["scope"])):
        files = sorted(by_scope.get(row["scope"], []), key=lambda item: item["path"])
        rust_lines = sum(f["lane_line_count"] or 0 for f in files if f["path"].endswith(".rs"))
        nonlocale_rust_lines = sum(
            f["lane_line_count"] or 0
            for f in files
            if f["path"].endswith(".rs") and not f["path"].endswith("/locales.rs")
        )
        test_count = sum(len(f["rust_test_functions"]) for f in files)
        locales_path = f"{row['scope']}/locales.rs"
        mod_path = f"{row['scope']}/mod.rs"
        locales_text = blob_at(args.repo, args.lane_ref, locales_path)
        mod_text = blob_at(args.repo, args.lane_ref, mod_path)
        rust_keys = rust_locale_keys(locales_text)
        uses = locale_uses(mod_text)
        for use in uses:
            if use["key"] not in rust_keys:
                mismatch = {
                    **use,
                    "scope": row["scope"],
                    "support_owner": row["support_owner"],
                    "path": mod_path,
                    "fallback_behavior": "copy-panics" if use["function"].startswith("copy") else "t-empty-string",
                }
                locale_mismatches.append(mismatch)
        oracle_locale = oracle_locale_keys(args.oracle, row["oracle_files"])
        oracle_key_set = set(oracle_locale["union_keys"])
        rust_key_set = set(rust_keys)
        scopes.append({
            **row,
            "lane_changed_file_count": len(files),
            "lane_total_line_count": sum(f["lane_line_count"] or 0 for f in files),
            "lane_rust_line_count": rust_lines,
            "lane_nonlocale_rust_line_count": nonlocale_rust_lines,
            "lane_nonlocale_rust_lines_divided_by_oracle_loc": round(nonlocale_rust_lines / row["oracle_loc"], 4),
            "lane_rust_lines_divided_by_oracle_loc": round(rust_lines / row["oracle_loc"], 4),
            "lane_test_function_count": test_count,
            "lane_files": files,
            "lane_overlap_state": "lane-modifies-support-owned-scope" if files else "no-visible-lane-diff",
            "rust_locale_key_count": len(rust_keys),
            "locale_key_comparison": {
                "oracle_union_key_count": len(oracle_key_set),
                "rust_key_count": len(rust_key_set),
                "oracle_keys_missing_in_rust_count": len(oracle_key_set - rust_key_set),
                "rust_extra_keys_count": len(rust_key_set - oracle_key_set),
                "oracle_keys_missing_in_rust": sorted(oracle_key_set - rust_key_set),
                "rust_extra_keys": sorted(rust_key_set - oracle_key_set),
                "oracle_locale_files": oracle_locale["files"],
                "oracle_missing_locale_files": oracle_locale["missing_files"],
            },
            "locale_use_count": len(uses),
            "missing_locale_use_count": sum(1 for m in locale_mismatches if m["scope"] == row["scope"]),
            "assessments": ASSESSMENTS.get(row["scope"], []),
        })

    report_original_lane = next((l for l in ownership["original_broad_lanes"] if l["lane"] == ORIGINAL_LANE), None)
    report = {
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "purpose": "Read-only reconciliation evidence for ui-settings-workspace lane versus reassigned support scopes.",
        "refs": {
            "base_ref": args.base_ref,
            "base_commit": base_commit,
            "base_commit_info": commit_info(args.repo, args.base_ref),
            "lane_ref": args.lane_ref,
            "lane_commit": lane_commit,
            "lane_commit_info": commit_info(args.repo, args.lane_ref),
            "merge_base": merge_base,
            "ownership_report_generated_at": ownership.get("generated_at"),
            "ownership_report_lane_head": None if report_original_lane is None else report_original_lane.get("head"),
            "ownership_report_lane_head_is_current_lane_head": None if report_original_lane is None else report_original_lane.get("head") == lane_commit,
        },
        "support_lanes": sorted(support_rows.values(), key=lambda item: item["lane"]),
        "summary": {
            "changed_client_file_count": len(all_changed_files),
            "overlap_file_count": len(overlap_files),
            "overlap_scope_count": len({f["scope"] for f in overlap_files}),
            "overlap_support_lane_count": len({f["support_owner"] for f in overlap_files}),
            "locale_mismatch_count": len(locale_mismatches),
            "classification_counts": [
                {"ownership_status": key[0], "owner": key[1], "file_count": count}
                for key, count in sorted(classification.items())
            ],
            "all_overlap_mod_files_were_three_line_placeholders_at_base": all(
                (f["base_line_count"] == 3)
                for f in overlap_files
                if f["path"].endswith("/mod.rs")
            ),
        },
        "scopes": scopes,
        "overlap_files": sorted(overlap_files, key=lambda item: item["path"]),
        "all_changed_files": sorted(all_changed_files, key=lambda item: item["path"]),
        "assessment_nature": "Assessments are verified file-content comparisons. Recommendations in README.md are reconciliation guidance, not evidence that either implementation is production-complete.",
    }

    (args.out_dir / "overlap-report.json").write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")

    with (args.out_dir / "overlap-files.csv").open("w", newline="") as fh:
        writer = csv.DictWriter(fh, fieldnames=[
            "path", "status", "scope", "support_owner", "base_line_count", "lane_line_count",
            "diff_added_lines", "diff_deleted_lines", "first_branch_commit", "first_branch_subject",
        ])
        writer.writeheader()
        for f in sorted(overlap_files, key=lambda item: item["path"]):
            first = f.get("first_branch_commit") or {}
            writer.writerow({
                "path": f["path"],
                "status": f["status"],
                "scope": f["scope"],
                "support_owner": f["support_owner"],
                "base_line_count": f["base_line_count"],
                "lane_line_count": f["lane_line_count"],
                "diff_added_lines": f["diff_added_lines"],
                "diff_deleted_lines": f["diff_deleted_lines"],
                "first_branch_commit": first.get("commit", ""),
                "first_branch_subject": first.get("subject", ""),
            })

    with (args.out_dir / "locale-key-mismatches.csv").open("w", newline="") as fh:
        writer = csv.DictWriter(fh, fieldnames=[
            "scope", "support_owner", "path", "line", "function", "key", "extraction", "fallback_behavior",
        ])
        writer.writeheader()
        for row in sorted(locale_mismatches, key=lambda item: (item["path"], item["line"], item["key"])):
            writer.writerow(row)

    print(json.dumps({
        "overlap_files": len(overlap_files),
        "overlap_scopes": len({f["scope"] for f in overlap_files}),
        "locale_mismatches": len(locale_mismatches),
        "out_dir": str(args.out_dir),
    }, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
