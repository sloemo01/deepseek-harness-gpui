"""Structural comparator for canonical client-half slot evidence.

Structural observations only; no pixels and no passing verdict. Visual rows
remain manual review; persisted-state parity is outside this module.
"""

from __future__ import annotations

import json
from collections import Counter
from datetime import datetime, timezone
from typing import Any, Optional

from .provenance import WKWEBVIEW_CAVEAT, visual_reference_status
from .redact import redact_json
from .schema import REPORT_SCHEMA, validate_evidence, validate_report

PASS_POLICY = (
    "This comparator never marks rows passed; passing requires later human review "
    "of authoritative OS-level visual evidence and persisted-state checks."
)

MISMATCH_STATUSES = {
    "content_mismatch",
    "state_mismatch",
    "order_mismatch",
    "missing_in_native",
    "missing_in_oracle",
}
NONNEGATIVE_STATES = {"registered", "rendered"}
NEGATIVE_STATES = {"hidden", "failed", "unhosted"}
UNKNOWN_STATES = {"mounting", "unknown"}


def utc_now_iso() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds").replace("+00:00", "Z")


def _unique(items: list[str]) -> list[str]:
    return list(dict.fromkeys(item for item in items if item))


def _owner(entry: dict[str, Any]) -> str:
    module = entry.get("module")
    entry_id = entry.get("entry_id")
    if module and entry_id:
        return f"{module}::{entry_id}"
    if entry_id:
        return str(entry_id)
    if module:
        return str(module)
    if entry.get("label"):
        return f"label:{entry['label']}"
    return "<unknown>"


def _identity(entry: dict[str, Any]) -> Optional[str]:
    module = entry.get("module")
    entry_id = entry.get("entry_id")
    if module and entry_id:
        return f"{module}::{entry_id}"
    if entry_id:
        return str(entry_id)
    if module:
        return str(module)
    return None


def _key(entry: dict[str, Any]) -> str:
    return "" if entry.get("key") is None else str(entry.get("key"))


def _entry_ref(entry: dict[str, Any], index: Optional[int] = None) -> dict[str, Any]:
    ref = {
        "slot": entry.get("slot"),
        "owner": _owner(entry),
    }
    if entry.get("key") is not None:
        ref["key"] = entry.get("key")
    if index is not None:
        ref["index"] = index
    if entry.get("surface_id") is not None:
        ref["surface_id"] = entry.get("surface_id")
    return ref


def _by_slot(entries: list[dict[str, Any]]) -> dict[str, list[dict[str, Any]]]:
    grouped: dict[str, list[dict[str, Any]]] = {}
    for entry in entries:
        grouped.setdefault(str(entry.get("slot")), []).append(entry)
    return grouped


def _pair_entries(
    oracle_entries: list[dict[str, Any]],
    native_entries: list[dict[str, Any]],
) -> tuple[list[tuple[int, int, dict[str, Any], dict[str, Any], str]], list[tuple[int, dict[str, Any]]], list[tuple[int, dict[str, Any]]]]:
    """Pair stable identities, then ordinal entries, only within the same key group."""


    pairs: list[tuple[int, int, dict[str, Any], dict[str, Any], str]] = []
    used_native: set[int] = set()
    used_oracle: set[int] = set()
    for oracle_index, oracle_entry in enumerate(oracle_entries):
        identity = _identity(oracle_entry)
        if identity is None:
            continue
        for native_index, native_entry in enumerate(native_entries):
            if native_index in used_native:
                continue
            if _identity(native_entry) == identity and _key(native_entry) == _key(oracle_entry):
                pairs.append((oracle_index, native_index, oracle_entry, native_entry, "module_or_entry_id"))
                used_oracle.add(oracle_index)
                used_native.add(native_index)
                break
    remaining_oracle = [(index, entry) for index, entry in enumerate(oracle_entries) if index not in used_oracle]
    remaining_native = [(index, entry) for index, entry in enumerate(native_entries) if index not in used_native]
    for oracle_index, oracle_entry in remaining_oracle:
        for position, (native_index, native_entry) in enumerate(remaining_native):
            if _key(native_entry) != _key(oracle_entry):
                continue
            pairs.append((oracle_index, native_index, oracle_entry, native_entry, "ordinal_without_owner"))
            used_oracle.add(oracle_index)
            used_native.add(native_index)
            remaining_native.pop(position)
            break
    missing_native = [(index, entry) for index, entry in enumerate(oracle_entries) if index not in used_oracle]
    missing_oracle = [(index, entry) for index, entry in enumerate(native_entries) if index not in used_native]
    pairs.sort(key=lambda item: (item[0], item[1]))
    return pairs, missing_native, missing_oracle


def _bounds_close(left: Any, right: Any, tolerance: float = 1.0) -> bool:
    if not (isinstance(left, list) and isinstance(right, list) and len(left) == 4 and len(right) == 4):
        return False
    try:
        return all(abs(float(a) - float(b)) <= tolerance for a, b in zip(left, right))
    except (TypeError, ValueError):
        return False


def _compare_pair(
    slot: str,
    oracle_index: int,
    native_index: int,
    oracle: dict[str, Any],
    native: dict[str, Any],
    pairing: str,
) -> dict[str, Any]:
    details: list[str] = []
    gaps: list[str] = []
    notes: list[str] = []
    oracle_state = str(oracle.get("state", "unknown"))
    native_state = str(native.get("state", "unknown"))
    if oracle_state in UNKNOWN_STATES or native_state in UNKNOWN_STATES:
        gaps.append("state evidence is mounting/unknown on at least one side")
    elif (oracle_state in NEGATIVE_STATES) != (native_state in NEGATIVE_STATES):
        details.append(f"state mismatch: oracle={oracle_state}, native={native_state}")
    elif oracle_state != native_state and oracle_state in NONNEGATIVE_STATES and native_state in NONNEGATIVE_STATES:
        notes.append(
            f"positive state evidence differs (oracle={oracle_state}, native={native_state}); registration is not proof of identical rendering"
        )
        gaps.append("render-state evidence strength differs")

    oracle_hosting = str(oracle.get("hosting", "unknown"))
    native_hosting = str(native.get("hosting", "unknown"))
    if oracle_hosting != "unknown" and native_hosting != "unknown" and oracle_hosting != native_hosting:
        details.append(f"hosting mismatch: oracle={oracle_hosting}, native={native_hosting}")

    if "order" in oracle and "order" in native and oracle.get("order") != native.get("order"):
        details.append(f"order field mismatch: oracle={oracle.get('order')}, native={native.get('order')}")
    elif ("order" in oracle) != ("order" in native):
        gaps.append("order field missing on one side")

    oracle_label = oracle.get("label")
    native_label = native.get("label")
    if oracle_label is not None and native_label is not None and str(oracle_label) != str(native_label):
        details.append("label mismatch")
    elif (oracle_label is None) != (native_label is None):
        gaps.append("label missing on one side")

    oracle_content = oracle.get("content") if isinstance(oracle.get("content"), dict) else {}
    native_content = native.get("content") if isinstance(native.get("content"), dict) else {}
    oracle_text_hash = oracle_content.get("text_sha256")
    native_text_hash = native_content.get("text_sha256")
    if oracle_text_hash and native_text_hash and oracle_text_hash != native_text_hash:
        details.append("content text hash mismatch")
    elif bool(oracle_text_hash) != bool(native_text_hash):
        gaps.append("content text evidence missing on one side")
    elif not oracle_text_hash and not native_text_hash:
        gaps.append("content text evidence missing on both sides")

    oracle_visible = oracle_content.get("visible")
    native_visible = native_content.get("visible")
    if isinstance(oracle_visible, bool) and isinstance(native_visible, bool) and oracle_visible != native_visible:
        details.append(f"visibility mismatch: oracle={oracle_visible}, native={native_visible}")
    elif isinstance(oracle_visible, bool) != isinstance(native_visible, bool):
        gaps.append("visibility evidence missing on one side")
    elif not isinstance(oracle_visible, bool) and not isinstance(native_visible, bool):
        gaps.append("visibility evidence missing on both sides")

    oracle_bounds = oracle_content.get("bounds")
    native_bounds = native_content.get("bounds")
    if oracle_bounds is not None and native_bounds is not None and not _bounds_close(oracle_bounds, native_bounds):
        details.append("bounds mismatch beyond 1 CSS px tolerance")
    elif (oracle_bounds is not None) != (native_bounds is not None):
        gaps.append("bounds evidence missing on one side")
    elif oracle_bounds is None and native_bounds is None:
        gaps.append("bounds evidence missing on both sides")

    content_conflicts = sorted(set(oracle_content.get("conflicts", [])) | set(native_content.get("conflicts", [])))
    if content_conflicts:
        gaps.append("conflicting merged probe content fields: " + ",".join(content_conflicts))

    if details:
        first = details[0]
        if first.startswith(("state mismatch", "hosting mismatch")):
            status = "state_mismatch"
        elif first.startswith("order field"):
            status = "order_mismatch"
        else:
            status = "content_mismatch"
    elif gaps:
        status = "match_limited"
    else:
        status = "match"
    row = {
        "slot": slot,
        "status": status,
        "pairing": pairing,
        "owner": _owner(oracle) if _owner(oracle) != "<unknown>" else _owner(native),
        "oracle": _entry_ref(oracle, oracle_index),
        "native": _entry_ref(native, native_index),
        "oracle_state": oracle_state,
        "native_state": native_state,
        "details": details,
        "evidence_gaps": gaps,
        "notes": notes,
    }
    if oracle.get("key") is not None or native.get("key") is not None:
        row["key"] = oracle.get("key", native.get("key"))
    return row


def _order_rows(
    slot: str,
    pairs: list[tuple[int, int, dict[str, Any], dict[str, Any], str]],
) -> list[dict[str, Any]]:
    """Detect relative-order inversions among paired entries per key group."""

    rows: list[dict[str, Any]] = []
    by_key: dict[str, list[tuple[int, int, int, dict[str, Any], dict[str, Any], str]]] = {}
    for pair_index, (oracle_index, native_index, oracle, native, pairing) in enumerate(pairs):
        key = str(oracle.get("key", native.get("key", "")) or "")
        by_key.setdefault(key, []).append((pair_index, oracle_index, native_index, oracle, native, pairing))
    for key, group in by_key.items():
        if len(group) < 2:
            continue
        oracle_sequence = [item[0] for item in sorted(group, key=lambda item: item[1])]
        native_sequence = [item[0] for item in sorted(group, key=lambda item: item[2])]
        if oracle_sequence != native_sequence:
            rows.append(
                {
                    "slot": slot,
                    "key": key or None,
                    "status": "order_mismatch",
                    "owner": "<multiple>",
                    "details": ["relative order of matched entries differs"],
                    "evidence_gaps": [],
                    "notes": [],
                }
            )
    return rows


def compare_theme(oracle_doc: dict[str, Any], native_doc: dict[str, Any]) -> list[dict[str, Any]]:
    """Compare normalized scalar theme fields and theme tokens structurally."""

    def split(theme: Any) -> tuple[dict[str, Any], dict[str, Any]]:
        if not isinstance(theme, dict):
            return {}, {}
        tokens = theme.get("tokens") if isinstance(theme.get("tokens"), dict) else {}
        fields = {str(key): value for key, value in theme.items() if key != "tokens" and value is not None}
        return dict(tokens), fields

    oracle_tokens, oracle_fields = split(oracle_doc.get("theme"))
    native_tokens, native_fields = split(native_doc.get("theme"))
    if not (oracle_tokens or native_tokens or oracle_fields or native_fields):
        return []
    details: list[str] = []
    gaps: list[str] = []
    for key in sorted(set(oracle_tokens) | set(native_tokens)):
        if key not in oracle_tokens:
            gaps.append(f"theme token {key} missing in oracle")
        elif key not in native_tokens:
            gaps.append(f"theme token {key} missing in native")
        elif oracle_tokens[key] != native_tokens[key]:
            details.append(f"theme token mismatch: {key}")
    for key in sorted(set(oracle_fields) | set(native_fields)):
        if key not in oracle_fields:
            gaps.append(f"theme field {key} missing in oracle")
        elif key not in native_fields:
            gaps.append(f"theme field {key} missing in native")
        elif oracle_fields[key] != native_fields[key]:
            details.append(f"theme field mismatch: {key}")
    status = "content_mismatch" if details else "match_limited" if gaps else "match"
    return [{
        "slot": "theme",
        "status": status,
        "pairing": "theme_document",
        "owner": "theme",
        "oracle": {"slot": "theme", "owner": "theme"},
        "native": {"slot": "theme", "owner": "theme"},
        "details": details,
        "evidence_gaps": gaps,
        "notes": ["theme comparison is structural/token-level; visual appearance still requires human review"],
    }]


def compare_slot_entries(
    slot: str,
    oracle_entries: list[dict[str, Any]],
    native_entries: list[dict[str, Any]],
) -> list[dict[str, Any]]:
    pairs, missing_native, missing_oracle = _pair_entries(oracle_entries, native_entries)
    rows = [
        _compare_pair(slot, oracle_index, native_index, oracle, native, pairing)
        for oracle_index, native_index, oracle, native, pairing in pairs
    ]
    for index, entry in missing_native:
        row = {
            "slot": slot,
            "status": "missing_in_native",
            "owner": _owner(entry),
            "oracle": _entry_ref(entry, index),
            "details": ["oracle slot entry has no native counterpart"],
            "evidence_gaps": [],
            "notes": [],
        }
        if entry.get("key") is not None:
            row["key"] = entry.get("key")
        rows.append(row)
    for index, entry in missing_oracle:
        row = {
            "slot": slot,
            "status": "missing_in_oracle",
            "owner": _owner(entry),
            "native": _entry_ref(entry, index),
            "details": ["native slot entry has no oracle counterpart"],
            "evidence_gaps": [],
            "notes": [],
        }
        if entry.get("key") is not None:
            row["key"] = entry.get("key")
        rows.append(row)
    rows.extend(_order_rows(slot, pairs))
    return rows


def _visual_ready(status: dict[str, Any]) -> bool:
    return bool(status.get("ready"))


def compare_evidence(oracle: dict[str, Any], native: dict[str, Any]) -> dict[str, Any]:
    """Compare canonical oracle/native evidence and return a redacted report."""

    validate_evidence(oracle)
    validate_evidence(native)
    if oracle.get("side") != "oracle" or native.get("side") != "native":
        raise ValueError("compare_evidence requires side=oracle evidence first and side=native evidence second")

    oracle_slots = oracle.get("slots", [])
    native_slots = native.get("slots", [])
    oracle_by_slot = _by_slot(oracle_slots)
    native_by_slot = _by_slot(native_slots)
    rows: list[dict[str, Any]] = []
    for slot in sorted(set(oracle_by_slot) | set(native_by_slot)):
        rows.extend(compare_slot_entries(slot, oracle_by_slot.get(slot, []), native_by_slot.get(slot, [])))
    rows.extend(compare_theme(oracle, native))

    counts = Counter(row["status"] for row in rows)
    compared_pairs = sum(1 for row in rows if "oracle" in row and "native" in row)
    mismatch = any(status in counts for status in MISMATCH_STATUSES)
    has_not_comparable_rows = counts.get("not_comparable", 0) > 0
    has_limited_rows = counts.get("match_limited", 0) > 0
    if mismatch:
        structural_verdict = "mismatch"
    elif compared_pairs == 0:
        structural_verdict = "not_comparable"
    elif has_not_comparable_rows:
        structural_verdict = "not_comparable"
    elif has_limited_rows:
        structural_verdict = "match_limited"
    else:
        structural_verdict = "match"

    oracle_visual = visual_reference_status(oracle)
    native_visual = visual_reference_status(native)
    visual_verdict = "manual_review_required" if _visual_ready(oracle_visual) and _visual_ready(native_visual) else "not_comparable"

    warnings: list[str] = []
    blocking: list[str] = []
    warnings.extend(oracle_visual.get("warnings", []))
    warnings.extend(native_visual.get("warnings", []))
    if native_visual.get("has_gpui_frame_capture"):
        warnings.append(WKWEBVIEW_CAVEAT)
    if not _visual_ready(native_visual):
        blocking.append("native user-visible visual evidence is missing its authoritative OS-level screencapture")
    if not _visual_ready(oracle_visual):
        blocking.append("oracle visual reference evidence is missing")
    oracle_collection = oracle.get("collection") if isinstance(oracle.get("collection"), dict) else {}
    native_collection = native.get("collection") if isinstance(native.get("collection"), dict) else {}
    if not oracle_collection.get("slots_complete"):
        blocking.append("oracle slot probe is not marked complete")
    if not native_collection.get("slots_complete"):
        blocking.append("native slot probe is not marked complete")
    if not oracle_collection.get("theme_complete"):
        blocking.append("oracle theme probe is not marked complete")
    if not native_collection.get("theme_complete"):
        blocking.append("native theme probe is not marked complete")
    if not oracle_slots and not native_slots:
        blocking.append("both slot evidence arrays are empty; absence of evidence is not evidence of absence")
    oracle_scenario = oracle.get("scenario") if isinstance(oracle.get("scenario"), dict) else {}
    native_scenario = native.get("scenario") if isinstance(native.get("scenario"), dict) else {}
    if oracle_scenario.get("id") and native_scenario.get("id") and oracle_scenario.get("id") != native_scenario.get("id"):
        blocking.append(
            f"scenario id mismatch: oracle={oracle_scenario.get('id')}, native={native_scenario.get('id')}"
        )
    if oracle_scenario.get("row_id") and native_scenario.get("row_id") and oracle_scenario.get("row_id") != native_scenario.get("row_id"):
        blocking.append(
            f"row id mismatch: oracle={oracle_scenario.get('row_id')}, native={native_scenario.get('row_id')}"
        )

    if structural_verdict == "mismatch":
        overall = "mismatch"
    elif structural_verdict in {"match", "match_limited"} and visual_verdict == "manual_review_required" and not blocking:
        overall = "manual_review_required"
    else:
        overall = "not_comparable"

    scenario = dict(oracle_scenario)
    for key, value in native_scenario.items():
        scenario.setdefault(key, value)
    report = {
        "schema": REPORT_SCHEMA,
        "generated_at": utc_now_iso(),
        "tool": {
            "name": "client-half-parity scaffold comparator",
            "version": "0.1.0-scaffold",
        },
        "scenario": scenario,
        "structural_verdict": structural_verdict,
        "visual_verdict": visual_verdict,
        "overall_verdict": overall,
        "pass_policy": PASS_POLICY,
        "summary": {
            "oracle_slot_entries": len(oracle_slots),
            "native_slot_entries": len(native_slots),
            "oracle_slots": len(oracle_by_slot),
            "native_slots": len(native_by_slot),
            "compared_entry_pairs": compared_pairs,
            "comparison_rows": len(rows),
            "status_counts": dict(sorted(counts.items())),
            "collection": {
                "oracle_slots_complete": bool(oracle_collection.get("slots_complete")),
                "native_slots_complete": bool(native_collection.get("slots_complete")),
                "oracle_theme_complete": bool(oracle_collection.get("theme_complete")),
                "native_theme_complete": bool(native_collection.get("theme_complete")),
                "oracle_visual_ready": _visual_ready(oracle_visual),
                "native_visual_ready": _visual_ready(native_visual),
            },
        },
        "provenance_warnings": _unique(warnings),
        "blocking_reasons": _unique(blocking),
        "visual_provenance": {
            "oracle": {
                "ready": _visual_ready(oracle_visual),
                "has_os_screencapture": bool(oracle_visual.get("has_os_screencapture")),
                "has_browser_viewport_capture": bool(oracle_visual.get("has_browser_viewport_capture")),
            },
            "native": {
                "ready": _visual_ready(native_visual),
                "has_os_screencapture": bool(native_visual.get("has_os_screencapture")),
                "has_gpui_frame_capture": bool(native_visual.get("has_gpui_frame_capture")),
                "capture_plane_caveat": WKWEBVIEW_CAVEAT,
            },
        },
        "rows": rows,
    }
    report = redact_json(report)
    validate_report(report)
    return report


def format_markdown(report: dict[str, Any]) -> str:
    """Render a compact human review preface for a JSON comparison report."""

    validate_report(report)
    counts = report.get("summary", {}).get("status_counts", {})
    lines = [
        "# Client-half structural comparison",
        "",
        f"Scenario: `{report.get('scenario', {}).get('id', 'unspecified')}`",
        f"Row: `{report.get('scenario', {}).get('row_id', 'unspecified')}`",
        "",
        f"Structural verdict: **{report['structural_verdict']}**",
        f"Visual verdict: **{report['visual_verdict']}**",
        f"Overall scaffold verdict: **{report['overall_verdict']}**",
        "",
        "> " + WKWEBVIEW_CAVEAT,
        "",
        "This report is not a pass. " + PASS_POLICY,
        "",
        "## Status counts",
        "",
    ]
    if counts:
        for status, count in counts.items():
            lines.append(f"- `{status}`: {count}")
    else:
        lines.append("- no comparison rows")
    blocking = report.get("blocking_reasons", [])
    if blocking:
        lines.extend(["", "## Blocking reasons", ""])
        lines.extend(f"- {reason}" for reason in blocking)
    warnings = report.get("provenance_warnings", [])
    if warnings:
        lines.extend(["", "## Provenance warnings", ""])
        lines.extend(f"- {warning}" for warning in warnings)
    lines.extend(["", "## Rows", "", "| Slot | Key | Owner | Status | Details |", "|---|---|---|---|---|"])
    for row in report.get("rows", [])[:100]:
        key = row.get("key") or ""
        details = "; ".join(row.get("details") or row.get("evidence_gaps") or [])
        lines.append(
            "| {slot} | {key} | {owner} | {status} | {details} |".format(
                slot=str(row.get("slot", "")).replace("|", "\\|"),
                key=str(key).replace("|", "\\|"),
                owner=str(row.get("owner", "")).replace("|", "\\|"),
                status=row.get("status", ""),
                details=details.replace("|", "\\|"),
            )
        )
    lines.append("")
    return "\n".join(lines)


def load_json(path: str) -> dict[str, Any]:
    with open(path, encoding="utf-8") as handle:
        value = json.load(handle)
    if not isinstance(value, dict):
        raise ValueError(f"{path} does not contain a JSON object")
    return value


def compare_files(oracle_path: str, native_path: str) -> dict[str, Any]:
    return compare_evidence(load_json(oracle_path), load_json(native_path))
