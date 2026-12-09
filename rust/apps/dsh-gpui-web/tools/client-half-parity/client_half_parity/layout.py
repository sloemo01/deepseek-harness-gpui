"""Artifact layout helpers for future goal-10.5 drivers.

This module creates directories and manifests only.  It does not launch DSH,
Chrome, screencapture, or any other application.
"""

from __future__ import annotations

import json
import re
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable, Union

from .provenance import WKWEBVIEW_CAVEAT
from .schema import RUN_MANIFEST_SCHEMA

_SAFE_CHARS = re.compile(r"[^A-Za-z0-9._-]+")


def utc_now_iso() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds").replace("+00:00", "Z")


def slugify(value: str, *, fallback: str = "unnamed", limit: int = 96) -> str:
    """Return a filesystem-safe artifact path component."""

    slug = _SAFE_CHARS.sub("-", str(value).strip()).strip(".-_").lower()
    if not slug:
        slug = fallback
    return slug[:limit].rstrip(".-_") or fallback


def artifact_layout(root: Union[str, Path], run_id: str, row_id: str, scenario_id: str) -> dict[str, Path]:
    """Return the canonical artifact paths for one row/scenario pair.

    The layout intentionally separates private raw driver output, redacted
    text artifacts, normalized evidence, captures, and comparison output.
    """

    base = Path(root) / "runs" / slugify(run_id, fallback="run") / "rows" / slugify(row_id, fallback="row")
    comparison = base / "comparisons" / slugify(scenario_id, fallback="scenario")
    return {
        "run": Path(root) / "runs" / slugify(run_id, fallback="run"),
        "row": base,
        "oracle_raw": base / "oracle" / "raw",
        "oracle_redacted": base / "oracle" / "redacted",
        "oracle_normalized": base / "oracle" / "normalized",
        "oracle_captures": base / "oracle" / "captures",
        "native_raw": base / "native" / "raw",
        "native_redacted": base / "native" / "redacted",
        "native_normalized": base / "native" / "normalized",
        "native_os_captures": base / "native" / "captures" / "os",
        "native_gpui_captures": base / "native" / "captures" / "gpui-diagnostic-only",
        "comparison": comparison,
        "matrix": Path(root) / "runs" / slugify(run_id, fallback="run") / "matrix" / "client-half-matrix.jsonl",
        "manifest": Path(root) / "runs" / slugify(run_id, fallback="run") / "manifest.json",
    }


def create_row_layout(root: Union[str, Path], run_id: str, row_id: str, scenario_id: str) -> dict[str, Path]:
    """Create the directory layout for one row/scenario and return its paths."""

    paths = artifact_layout(root, run_id, row_id, scenario_id)
    for key in (
        "oracle_raw",
        "oracle_redacted",
        "oracle_normalized",
        "oracle_captures",
        "native_raw",
        "native_redacted",
        "native_normalized",
        "native_os_captures",
        "native_gpui_captures",
        "comparison",
    ):
        paths[key].mkdir(parents=True, exist_ok=True)
    paths["matrix"].parent.mkdir(parents=True, exist_ok=True)
    return paths


def init_run(root: Union[str, Path], run_id: str, rows: Iterable[str] = ()) -> dict[str, Any]:
    """Initialize a run directory with an explicit not-run manifest.

    No app is launched and no row is marked passing.  `rows` may contain row
    identifiers a later driver intends to materialize from the goal-9 ledger.
    """

    row_list = [str(row) for row in rows]
    run_dir = Path(root) / "runs" / slugify(run_id, fallback="run")
    run_dir.mkdir(parents=True, exist_ok=True)
    (run_dir / "matrix").mkdir(parents=True, exist_ok=True)
    manifest = {
        "schema": RUN_MANIFEST_SCHEMA,
        "run_id": str(run_id),
        "created_at": utc_now_iso(),
        "status": "planned_not_run",
        "goal": "10.5",
        "rows": [
            {
                "row_id": row,
                "status": "planned_not_run",
                "evidence_materialized": False,
            }
            for row in row_list
        ],
        "capture_caveat": WKWEBVIEW_CAVEAT,
        "pass_policy": (
            "No scaffold-created row is a pass. A future report may record a human verdict only after "
            "structural comparison, authoritative visual review, and persisted-state checks."
        ),
    }
    manifest_path = run_dir / "manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return {"run": run_dir, "manifest": manifest_path, "manifest_json": manifest}
