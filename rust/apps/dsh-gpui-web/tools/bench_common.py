#!/usr/bin/env python3
"""Shared measurement helpers for the benchmark tools in this directory.

Used by launch-bench.py, packaged-perf-bench.py and native-memory-benchmark.py:

- process-table parsing and descendant-tree walking, producing per-process
  rows with roles (client / host / worker / other) instead of one aggregate,
- macOS phys_footprint collection, tolerant of processes exiting mid-sample,
- explicit topology metadata (parent/child edges, depth, process counts),
- safety-checked fixture restoration (never follows symlinked targets,
  never writes outside the harness-owned root),
- honest plugin-cohort composition (synthetic vs real market vs fixture),
- per-role percentile summaries across sample rows.

Nothing here launches the app under test; the only subprocesses are ps(1)
and footprint(1). Memory sizes carry their unit in the key name: rss_kib is
KiB as reported by ps, footprint_bytes is bytes as reported by footprint.
"""

from __future__ import annotations

import math
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess

# The plugin worker's command line is either .../Resources/runtime/bin/node or
# .../Contents/MacOS/../Resources/runtime/bin/node (the packaged layout); both
# contain this marker. The supervised Host is spawned as `dsh desktop-host`;
# the web Host binary is dsh-web. Everything else is reported as "other".
WORKER_COMMAND_MARKER = "runtime/bin/node"
HOST_COMMAND_MARKERS = ("desktop-host",)
HOST_BINARY_NAMES = ("dsh-web",)

PS_TABLE_COMMAND = ["/bin/ps", "-axo", "pid=,ppid=,rss=,command="]

_PS_ROW = re.compile(r"^\s*(\d+)\s+(\d+)\s+(\d+)\s+(.*\S)\s*$")
_FOOTPRINT = re.compile(r"^\s*phys_footprint:\s+([0-9]+)\s*B\s*$", re.MULTILINE)


def parse_ps_table(text: str) -> dict[int, dict]:
    """Parse `ps -axo pid=,ppid=,rss=,command=` output into {pid: row}.

    Rows that do not carry three numeric fields followed by a command are
    skipped rather than failing the sample.
    """
    table = {}
    for line in text.splitlines():
        match = _PS_ROW.match(line)
        if not match:
            continue
        pid, ppid, rss_kib = int(match.group(1)), int(match.group(2)), int(match.group(3))
        table[pid] = {"ppid": ppid, "rss_kib": rss_kib, "command": match.group(4)}
    return table


def capture_ps_table() -> dict[int, dict]:
    rows = subprocess.run(PS_TABLE_COMMAND, check=True, capture_output=True, text=True).stdout
    return parse_ps_table(rows)


def command_basename(command: str) -> str:
    """The argv[0] basename of a ps command line, best effort."""
    head = command.split(None, 1)[0] if command.split() else command
    return os.path.basename(head) or head


def classify_command(command: str) -> str:
    """Classify a ps command line as worker, host or other.

    The root of a sampled tree is never classified here; callers assign its
    role explicitly (the client UI or a known Host root).
    """
    if WORKER_COMMAND_MARKER in command:
        return "worker"
    if any(marker in command for marker in HOST_COMMAND_MARKERS):
        return "host"
    if command_basename(command) in HOST_BINARY_NAMES:
        return "host"
    return "other"


def parse_footprint_bytes(text: str) -> int | None:
    """Parse the phys_footprint auxiliary line of `footprint -f bytes` output.

    Matches only the phys_footprint line itself, never phys_footprint_peak,
    and only byte units (the -f bytes format). Returns None when absent.
    """
    match = _FOOTPRINT.search(text)
    return int(match.group(1)) if match else None


def phys_footprint_bytes(pid: int, timeout: float = 2.0) -> int | None:
    """phys_footprint of one process in bytes, or None whenever unavailable.

    footprint(1) can fail for processes that exit mid-sample, zombies, or
    processes outside the caller's permissions; a missing value is honest
    output, not a benchmark failure.
    """
    try:
        result = subprocess.run(
            ["footprint", "-f", "bytes", "-p", str(pid)],
            capture_output=True, text=True, timeout=timeout,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    return parse_footprint_bytes(result.stdout or "")


def sample_tree(root_pid: int, table: dict[int, dict], root_role: str = "client",
                footprint: bool = False) -> dict:
    """Walk the descendant tree of root_pid in a parsed ps table.

    Returns per-process rows in preorder (the root first), explicit topology
    metadata, and per-role plus whole-tree totals. Raises ValueError when the
    root is absent from the table (it exited before sampling).
    """
    if root_pid not in table:
        raise ValueError(f"pid {root_pid} is not in the process table")
    children: dict[int, list[int]] = {}
    for pid, row in table.items():
        children.setdefault(row["ppid"], []).append(pid)
    for siblings in children.values():
        siblings.sort()
    processes = []
    edges = []
    seen = set()
    stack = [(root_pid, 0)]
    while stack:
        pid, depth = stack.pop()
        if pid in seen or pid not in table:
            continue
        seen.add(pid)
        row = table[pid]
        role = root_role if pid == root_pid else classify_command(row["command"])
        if pid != root_pid:
            edges.append([row["ppid"], pid])
        processes.append({
            "pid": pid,
            "ppid": row["ppid"],
            "role": role,
            "depth": depth,
            "rss_kib": row["rss_kib"],
            "footprint_bytes": phys_footprint_bytes(pid) if footprint else None,
            "command": command_basename(row["command"]),
        })
        for child in reversed(children.get(pid, [])):
            stack.append((child, depth + 1))
    role_totals: dict[str, dict] = {}
    totals = {"rss_kib": 0, "footprint_bytes": 0, "footprint_missing": 0, "processes": 0}
    for process in processes:
        for bucket in (totals, role_totals.setdefault(process["role"], {
            "rss_kib": 0, "footprint_bytes": 0, "footprint_missing": 0, "processes": 0,
        })):
            bucket["rss_kib"] += process["rss_kib"]
            if process["footprint_bytes"] is None:
                bucket["footprint_missing"] += 1
            else:
                bucket["footprint_bytes"] += process["footprint_bytes"]
            bucket["processes"] += 1
    edges.sort()
    return {
        "root_pid": root_pid,
        "root_role": root_role,
        "footprint_collected": bool(footprint),
        "processes": processes,
        "edges": edges,
        "process_count": len(processes),
        "max_depth": max((process["depth"] for process in processes), default=0),
        "role_totals": role_totals,
        "totals": totals,
    }


def safe_restore_tree(source, target, root, ignore=None) -> None:
    """Replace target with a copy of source, refusing anything unsafe.

    root is the harness-owned directory the target must stay inside (a scratch
    work directory or a packaged app home). A symlinked target is refused
    rather than followed, a target escaping root is refused, and the source is
    only ever read. Deletion failures surface instead of being ignored, so a
    benchmark never measures a half-restored profile.
    """
    source, target, root = Path(source), Path(target), Path(root)
    if not source.is_dir():
        raise ValueError(f"restore source is not a directory: {source}")
    resolved_root = root.resolve()
    if not target.parent.resolve().is_relative_to(resolved_root):
        raise ValueError(f"restore target {target} is outside {resolved_root}")
    if target.is_symlink():
        raise ValueError(f"refusing to restore over a symlink: {target}")
    if target.exists():
        if not target.resolve().is_relative_to(resolved_root):
            raise ValueError(f"restore target {target} resolves outside {resolved_root}")
        shutil.rmtree(target)
    shutil.copytree(source, target, symlinks=True, ignore=ignore)


def cohort_composition(manifest: dict) -> dict:
    """Honest composition of a plugin-cohort.json manifest, by install spec.

    Counts synthetic entries (synthetic: specs from setup-plugin-count.py),
    real market entries pinned to a commit (git+ specs), fixture entries
    (file: specs) and anything unclassified, so a measurement report states
    the mix it measured instead of implying a real-market cohort.
    """
    composition = {
        "total": 0, "synthetic": 0, "real_market": 0, "fixture": 0, "unclassified": 0,
        "real_market_names": [],
    }
    for name in sorted(manifest):
        info = manifest[name]
        spec = info.get("spec", "") if isinstance(info, dict) else ""
        composition["total"] += 1
        if spec.startswith("synthetic:"):
            composition["synthetic"] += 1
        elif spec.startswith("git+"):
            composition["real_market"] += 1
            composition["real_market_names"].append(name)
        elif spec.startswith("file:"):
            composition["fixture"] += 1
        else:
            composition["unclassified"] += 1
    return composition


def percentiles(values, unit: str) -> dict:
    values = sorted(value for value in values if value is not None)
    return {
        "n": len(values),
        f"median_{unit}": statistics.median(values) if values else None,
        f"p90_{unit}": values[math.ceil(len(values) * 0.9) - 1] if values else None,
    }


def summarize_role_memory(rows: list[dict]) -> dict:
    """Per-role rss/footprint percentiles across sample rows carrying process_tree.

    Footprint percentiles are built only from rows that collected footprints,
    and only from role totals with no missing process: a partial sum would
    silently understate the role, so an incomplete total contributes nothing.
    """
    rss = {}
    foot = {}
    for row in rows:
        tree = row.get("process_tree") or {}
        collected = bool(tree.get("footprint_collected"))
        for role, totals in (tree.get("role_totals") or {}).items():
            rss.setdefault(role, []).append(totals.get("rss_kib"))
            if collected and not totals.get("footprint_missing"):
                foot.setdefault(role, []).append(totals.get("footprint_bytes"))
    summary = {}
    for role in sorted(set(rss) | set(foot)):
        summary[role] = {"rss_kib": percentiles(rss.get(role, []), "kib")}
        if role in foot:
            summary[role]["footprint_bytes"] = percentiles(foot[role], "bytes")
    return summary
