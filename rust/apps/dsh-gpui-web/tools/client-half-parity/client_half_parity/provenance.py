"""Capture-plane provenance helpers for goal 10.5 client-half parity.

The central rule encoded here is deliberate and load-bearing: a GPUI frame
capture is not user-visible truth for plugin UI, because WKWebView plugin
surfaces are composited outside the GPUI frame.  Native visual claims require
an OS-level screencapture.
"""

from __future__ import annotations

from typing import Any, Iterable, Optional

WKWEBVIEW_CAVEAT = (
    "GPUI frame capture records only the GPUI-composited frame and excludes "
    "WKWebView plugin surfaces; OS-level screencapture is authoritative for "
    "user-visible native plugin UI."
)

VISUAL_AUTHORITY_POLICY = (
    "native visual evidence requires kind=os_screencapture; oracle visual "
    "evidence accepts kind=os_screencapture or kind=browser_viewport_capture; "
    "gpui_frame_capture is diagnostic-only for plugin surfaces"
)

CAPTURE_KINDS = frozenset(
    {
        "os_screencapture",
        "gpui_frame_capture",
        "browser_viewport_capture",
        "diagnostic_capture",
    }
)

PROBE_KINDS = frozenset(
    {
        "dom_probe",
        "native_diagnostic",
        "bridge_catalog_probe",
        "manual_observation",
        "artifact_reference",
    }
)

EVIDENCE_KINDS = CAPTURE_KINDS | PROBE_KINDS

_KIND_ALIASES = {
    "os": "os_screencapture",
    "os_capture": "os_screencapture",
    "os_screenshot": "os_screencapture",
    "os_screencapture": "os_screencapture",
    "screencapture": "os_screencapture",
    "screen_capture": "os_screencapture",
    "gpui": "gpui_frame_capture",
    "gpui_frame": "gpui_frame_capture",
    "gpui_frame_capture": "gpui_frame_capture",
    "frame": "gpui_frame_capture",
    "frame_capture": "gpui_frame_capture",
    "browser": "browser_viewport_capture",
    "browser_capture": "browser_viewport_capture",
    "browser_viewport": "browser_viewport_capture",
    "browser_viewport_capture": "browser_viewport_capture",
    "viewport_capture": "browser_viewport_capture",
    "diagnostic": "diagnostic_capture",
    "diagnostic_capture": "diagnostic_capture",
    "dom": "dom_probe",
    "dom_probe": "dom_probe",
    "native": "native_diagnostic",
    "native_diagnostic": "native_diagnostic",
    "native_snapshot": "native_diagnostic",
    "bridge": "bridge_catalog_probe",
    "bridge_catalog": "bridge_catalog_probe",
    "bridge_catalog_probe": "bridge_catalog_probe",
    "manual": "manual_observation",
    "manual_observation": "manual_observation",
    "artifact": "artifact_reference",
    "artifact_reference": "artifact_reference",
}

_AUTHORITY_FOR = {
    "os_screencapture": ["user_visible"],
    "browser_viewport_capture": ["oracle_web_visual"],
    "gpui_frame_capture": ["gpui_pixels_only"],
    "diagnostic_capture": ["diagnostics"],
    "dom_probe": ["structure", "text", "theme"],
    "native_diagnostic": ["structure", "surface_state"],
    "bridge_catalog_probe": ["structure", "registration"],
    "manual_observation": ["human_review"],
    "artifact_reference": ["reference"],
}


def canonical_kind(kind: Any, *, default: Optional[str] = None) -> str:
    """Return the canonical provenance kind for `kind`.

    Aliases are accepted so later drivers can use natural names such as
    "screencapture" or "frame" without weakening the recorded authority.
    """

    if kind is None:
        if default is None:
            raise ValueError("capture/evidence kind is required")
        kind = default
    key = str(kind).strip().lower().replace("-", "_").replace(" ", "_")
    canonical = _KIND_ALIASES.get(key, key)
    if canonical not in EVIDENCE_KINDS:
        raise ValueError(f"unsupported capture/evidence kind: {kind!r}")
    return canonical


def _as_notes(notes: Any) -> list[str]:
    if notes is None:
        return []
    if isinstance(notes, str):
        return [notes]
    if isinstance(notes, Iterable):
        return [str(note) for note in notes]
    return [str(notes)]


def capture_record(
    kind: str,
    *,
    path: Optional[str] = None,
    captured_at: Optional[str] = None,
    sha256: Optional[str] = None,
    window: Optional[dict[str, Any]] = None,
    notes: Any = None,
    extra: Optional[dict[str, Any]] = None,
) -> dict[str, Any]:
    """Build a normalized capture/probe provenance record.

    `gpui_frame_capture` always carries `excludes_wkwebview_plugin_surfaces`:
    callers cannot opt out of that fact by omitting or overriding the flag.
    """

    canonical = canonical_kind(kind)
    record: dict[str, Any] = dict(extra or {})
    record["kind"] = canonical
    if path is not None:
        record["path"] = str(path)
    if captured_at is not None:
        record["captured_at"] = str(captured_at)
    if sha256 is not None:
        record["sha256"] = str(sha256)
    if window is not None:
        record["window"] = dict(window)
    record.setdefault("authoritative_for", list(_AUTHORITY_FOR[canonical]))
    record["excludes_wkwebview_plugin_surfaces"] = canonical == "gpui_frame_capture"
    note_list = _as_notes(record.get("notes")) + _as_notes(notes)
    if canonical == "gpui_frame_capture":
        record["capture_plane_caveat"] = WKWEBVIEW_CAVEAT
    if note_list:
        # Preserve order while removing exact duplicates.
        record["notes"] = list(dict.fromkeys(note_list))
    elif "notes" in record:
        record.pop("notes")
    return record


def coerce_capture(item: Any, *, default_kind: Optional[str] = None) -> dict[str, Any]:
    """Normalize a string or mapping into a provenance record.

    A bare string is a path.  Without an explicit kind it is recorded as a
    diagnostic capture, never silently promoted to visual evidence.
    """

    inferred = False
    if isinstance(item, str):
        kind = default_kind or "diagnostic_capture"
        inferred = default_kind is None
        return capture_record(
            kind,
            path=item,
            notes=["kind inferred as diagnostic_capture; later drivers should record an explicit kind"] if inferred else None,
        )
    if not isinstance(item, dict):
        raise ValueError(f"capture/evidence record must be an object or path string, got {type(item).__name__}")
    raw = dict(item)
    inferred = "kind" not in raw and default_kind is None
    kind = canonical_kind(raw.pop("kind", None), default=default_kind or "diagnostic_capture")
    path = raw.pop("path", raw.pop("file", raw.pop("artifact", None)))
    captured_at = raw.pop("captured_at", raw.pop("capturedAt", None))
    sha256 = raw.pop("sha256", raw.pop("sha", None))
    window = raw.pop("window", None)
    notes = raw.pop("notes", None)
    record = capture_record(
        kind,
        path=path,
        captured_at=captured_at,
        sha256=sha256,
        window=window if isinstance(window, dict) else None,
        notes=notes,
        extra=raw,
    )
    if inferred:
        record.setdefault("notes", []).append(
            "kind inferred as diagnostic_capture; later drivers should record an explicit kind"
        )
    return record


def is_capture(record: dict[str, Any]) -> bool:
    return record.get("kind") in CAPTURE_KINDS


def is_visual_reference(record: dict[str, Any], side: str) -> bool:
    """Whether `record` can be the visual reference for `side`.

    Native requires OS-level screencapture.  Oracle web evidence may use an
    OS capture or a browser viewport capture because the oracle's plugin UI is
    part of the browser-rendered page.  Cross-plane image comparison still
    requires human review; this helper does not create a passing verdict.
    """

    kind = record.get("kind")
    if side == "native":
        return kind == "os_screencapture"
    if side == "oracle":
        return kind in {"os_screencapture", "browser_viewport_capture"}
    return False


def dedupe_records(records: Iterable[dict[str, Any]]) -> list[dict[str, Any]]:
    """Dedupe provenance records by kind/path/hash while preserving order."""

    result: list[dict[str, Any]] = []
    seen: set[tuple[Any, Any, Any]] = set()
    for record in records:
        key = (record.get("kind"), record.get("path"), record.get("sha256"))
        if key in seen:
            continue
        seen.add(key)
        result.append(record)
    return result


def capture_warnings(side: str, records: Iterable[dict[str, Any]]) -> list[str]:
    """Return machine-actionable capture-plane warnings for one side."""

    records = list(records)
    warnings: list[str] = []
    kinds = {record.get("kind") for record in records}
    if side == "native":
        if "gpui_frame_capture" in kinds:
            warnings.append(WKWEBVIEW_CAVEAT)
        if "os_screencapture" not in kinds:
            warnings.append(
                "native evidence has no OS-level screencapture; visual client-half parity is not comparable"
            )
    elif side == "oracle":
        if not ({"os_screencapture", "browser_viewport_capture"} & kinds):
            warnings.append(
                "oracle evidence has neither an OS-level screencapture nor a browser viewport capture; visual reference is missing"
            )
    return warnings


def visual_reference_status(evidence: dict[str, Any]) -> dict[str, Any]:
    """Summarize whether canonical evidence has a usable visual reference."""

    side = evidence.get("side")
    records: list[dict[str, Any]] = []
    visual = evidence.get("visual_evidence") or {}
    authoritative = visual.get("authoritative_capture")
    if isinstance(authoritative, dict):
        records.append(authoritative)
    for record in visual.get("reference_captures") or []:
        if isinstance(record, dict):
            records.append(record)
    for record in evidence.get("capture_provenance") or []:
        if isinstance(record, dict) and is_capture(record):
            records.append(record)
    records = dedupe_records(records)
    ready = any(is_visual_reference(record, side) for record in records)
    return {
        "side": side,
        "ready": ready,
        "records": records,
        "has_os_screencapture": any(record.get("kind") == "os_screencapture" for record in records),
        "has_browser_viewport_capture": any(record.get("kind") == "browser_viewport_capture" for record in records),
        "has_gpui_frame_capture": any(record.get("kind") == "gpui_frame_capture" for record in records),
        "warnings": capture_warnings(side, records),
    }
