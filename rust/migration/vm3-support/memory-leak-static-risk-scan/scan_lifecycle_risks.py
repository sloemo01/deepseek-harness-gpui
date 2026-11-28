#!/usr/bin/env python3
"""Read-only lifecycle/leak static scan for the TypeScript oracle and Rust GPUI migration.

This script intentionally uses lexical evidence only. It does not compile, mutate,
or execute either repository. Its positive hits are facts about source text; its
risk confirmations are static-heuristic evidence and are labeled as such.
"""

from __future__ import annotations

import csv
import json
import os
import re
import sys
from pathlib import Path

OUTPUT_DIR = Path(__file__).resolve().parent
RUST_ROOT = Path("/Users/devin/repos/deepseek-harness-gpui")
TS_ROOT = Path("/Users/devin/repos/deepseek-harness")

PATTERNS: dict[str, dict[str, str]] = {
    "listeners": {
        "rust": r"\.subscribe(?:_any|_key)?\s*\(|listeners\s*:",
        "typescript": r"\.on\s*\(|\.once\s*\(|addEventListener\s*\(|subscribe(?:Any|Key)?\s*\(",
    },
    "timers": {
        "rust": r"tokio::time::sleep|time::sleep|interval\s*\(",
        "typescript": r"setInterval\s*\(|setTimeout\s*\(",
    },
    "tasks_processes": {
        "rust": r"tokio::spawn\s*\(|cx\.spawn\s*\(|Command::new|kill_on_drop|process_group",
        "typescript": r"child_process|spawn\s*\(|execa|\.kill\s*\(",
    },
    "streams_queues": {
        "rust": r"unbounded_channel|mpsc::unbounded|broadcast::channel|VecDeque<|stream::unfold",
        "typescript": r"new Deque|AsyncIterable|yield\*|yield\s",
    },
    "watchers": {
        "rust": r"watch::channel|\.watch\s*\(|notify::|watcher",
        "typescript": r"\.watch\s*\(|watch\s*\(|chokidar|fs\.watch",
    },
    "caches_collections": {
        "rust": r"HashMap<|BTreeMap<|HashSet<|OnceCell|cache|Cache",
        "typescript": r"new Map|new Set|WeakMap|WeakRef|cache|Cache",
    },
    "cleanup": {
        "rust": r"impl(?:<[^>]*>)?\s+Drop\s+for|fn dispose|\.dispose\s*\(|cancel\s*\(",
        "typescript": r"clearInterval|clearTimeout|removeEventListener|dispose\s*\(|ctx\.effect|Symbol\.dispose|\.unsubscribe\s*\(",
    },
}


def iter_files(root: Path, tree: str):
    if tree == "rust":
        base = root / "rust" / "crates"
        suffixes = {".rs"}
        include = lambda p: "/tests/" not in p.as_posix() and not p.name.endswith(".test.rs")
    else:
        base = root / "packages"
        suffixes = {".ts"}
        include = lambda p: "/src/" in p.as_posix() and "/tests/" not in p.as_posix()
    if not base.exists():
        return
    for dirpath, dirnames, filenames in os.walk(base):
        dirnames[:] = [d for d in dirnames if d not in {".git", "node_modules", "target", "lib", "dist"}]
        for filename in filenames:
            path = Path(dirpath) / filename
            if path.suffix in suffixes and include(path):
                yield path


def scan_tree(root: Path, tree: str) -> tuple[list[dict[str, object]], list[dict[str, object]]]:
    rows: list[dict[str, object]] = []
    examples: list[dict[str, object]] = []
    regexes = {category: re.compile(patterns[tree]) for category, patterns in PATTERNS.items()}
    aggregate = {
        category: {"files": set(), "matches": 0, "examples": []}
        for category in PATTERNS
    }
    file_count = 0
    for path in iter_files(root, tree):
        file_count += 1
        try:
            lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
        except OSError:
            continue
        rel = path.relative_to(root).as_posix()
        for lineno, line in enumerate(lines, 1):
            for category, regex in regexes.items():
                matches = regex.findall(line)
                if not matches:
                    continue
                item = aggregate[category]
                item["files"].add(rel)
                item["matches"] += len(matches)
                if len(item["examples"]) < 12:
                    example = {
                        "path": rel,
                        "line": lineno,
                        "snippet": line.strip()[:240],
                        "category": category,
                    }
                    item["examples"].append(example)
                    examples.append(example)
    for category, item in aggregate.items():
        rows.append(
            {
                "tree": tree,
                "category": category,
                "files": len(item["files"]),
                "matches": item["matches"],
                "source_files_scanned": file_count,
            }
        )
    return rows, examples


def line_index(path: Path, needles: list[str]) -> dict[str, list[dict[str, object]]]:
    lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    result: dict[str, list[dict[str, object]]] = {}
    for needle in needles:
        result[needle] = [
            {"line": number, "snippet": line.strip()[:240]}
            for number, line in enumerate(lines, 1)
            if needle in line
        ][:20]
    return result


def validate_static_risks() -> dict[str, object]:
    """Validate textual preconditions for the curated risks.

    A true value means the source still exhibits the exact pattern cited in the
    report. These are not proofs of runtime leakage; README.md separates the
    verified lexical facts from lifecycle inference.
    """
    rust = RUST_ROOT
    ts = TS_ROOT
    files = {
        "rust_listener_buffer": rust / "rust/crates/api/session-controller/src/units/u002/listeners.rs",
        "rust_history_controller": rust / "rust/crates/api/session-controller/src/units/u002/history_controller.rs",
        "rust_manager": rust / "rust/crates/api/session-controller/src/units/u003/manager.rs",
        "rust_projections": rust / "rust/crates/api/session-controller/src/units/u003/projections.rs",
        "rust_commands": rust / "rust/crates/api/session-controller/src/units/u002/commands.rs",
        "ts_listener": ts / "packages/api/session-controller/src/history/listener.ts",
        "ts_manager": ts / "packages/api/session-controller/src/client/sessions/manager.ts",
        "ts_commands": ts / "packages/api/session-controller/src/commands.ts",
    }
    missing = [name for name, path in files.items() if not path.exists()]
    if missing:
        return {"error": "missing expected source files", "missing": missing}

    listeners = files["rust_listener_buffer"].read_text(encoding="utf-8")
    history = files["rust_history_controller"].read_text(encoding="utf-8")
    manager = files["rust_manager"].read_text(encoding="utf-8")
    projections = files["rust_projections"].read_text(encoding="utf-8")
    rust_commands = files["rust_commands"].read_text(encoding="utf-8")
    ts_listener = files["ts_listener"].read_text(encoding="utf-8")
    ts_manager = files["ts_manager"].read_text(encoding="utf-8")
    ts_commands = files["ts_commands"].read_text(encoding="utf-8")

    prompt_mentions = [line for line in rust_commands.splitlines() if "prompt_receipts" in line]
    checks = {
        "listener_buffer_drop_dispose_missing": {
            "confirmed": (
                "pub fn dispose(&self)" in listeners
                and "Drop for ListenerBuffer" not in listeners
                and "stream::unfold" in history
                and ".dispose()" not in history
            ),
            "kind": "static negative/positive pattern evidence",
        },
        "oracle_listener_has_finally_dispose": {
            "confirmed": "finally" in ts_listener and "this[Symbol.dispose]()" in ts_listener,
            "kind": "oracle comparison evidence",
        },
        "projection_listener_arc_cycle_preconditions": {
            "confirmed": (
                "let projections = store.clone();" in manager
                and "store.subscribe_any" in manager
                and "any_listeners" in projections
                and ".push(listener.clone())" in projections
                and "state.projection_subscriptions.remove(session_id);" in manager
            ),
            "kind": "static object-graph evidence; runtime leak inference documented separately",
        },
        "oracle_projection_pattern_is_same_but_js_gc": {
            "confirmed": "const projections = store" in ts_manager and "store.subscribeAny" in ts_manager,
            "kind": "oracle comparison evidence",
        },
        "prompt_receipts_strong_map_no_eviction": {
            "confirmed": (
                "prompt_receipts: std::sync::Mutex<HashMap<String" in rust_commands
                and not any(".remove" in line for line in prompt_mentions)
                and "new WeakMap<Session" in ts_commands
            ),
            "kind": "static collection-lifetime evidence",
        },
    }

    evidence_files = {
        "rust_listener_buffer": ["pub fn dispose(&self)", "state.inputs.push_back", "state.cleanup.push"],
        "rust_history_controller": ["stream::unfold", "listener.next().await"],
        "rust_manager": ["let projections = store.clone();", "store.subscribe_any", "projection_subscriptions.remove"],
        "rust_projections": ["any_listeners", "push(listener.clone())"],
        "rust_commands": ["prompt_receipts", "entry.1", "entry.2"],
        "ts_listener": ["constructor(ctx: Context", "finally", "[Symbol.dispose]()"],
        "ts_commands": ["new WeakMap<Session", "receipts.messages.add", "receipts.requests.add"],
    }
    evidence: dict[str, object] = {}
    for name, needles in evidence_files.items():
        evidence[name] = line_index(files[name], needles)
    return {"checks": checks, "line_evidence": evidence}


def main() -> int:
    all_rows: list[dict[str, object]] = []
    examples: dict[str, object] = {}
    for tree, root in (("rust", RUST_ROOT), ("typescript", TS_ROOT)):
        rows, tree_examples = scan_tree(root, tree)
        all_rows.extend(rows)
        examples[tree] = tree_examples

    csv_path = OUTPUT_DIR / "pattern-inventory.csv"
    with csv_path.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.DictWriter(
            handle,
            fieldnames=["tree", "category", "files", "matches", "source_files_scanned"],
        )
        writer.writeheader()
        writer.writerows(all_rows)

    validation = validate_static_risks()
    scan = {
        "scan_type": "read-only lexical lifecycle/leak scan",
        "roots": {
            "rust": str(RUST_ROOT),
            "typescript_oracle": str(TS_ROOT),
        },
        "scope_notes": {
            "rust": "rust/crates/**/*.rs excluding tests directories",
            "typescript": "packages/**/src/**/*.ts excluding tests directories",
        },
        "inventory": all_rows,
        "examples_first_12_per_tree_category": examples,
        "curated_static_validation": validation,
    }
    json_path = OUTPUT_DIR / "scan-results.json"
    json_path.write_text(json.dumps(scan, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(json.dumps({"wrote": [csv_path.name, json_path.name], "checks": validation.get("checks", {})}, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
