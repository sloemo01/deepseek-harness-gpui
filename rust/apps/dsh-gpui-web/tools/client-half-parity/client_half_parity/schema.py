"""Small built-in schema checks for the client-half parity scaffold.

JSON Schema documents in `schema/` are the authoritative machine-readable
contracts.  This module implements dependency-free checks used by the CLI and
unit tests; it is intentionally narrower than a full JSON Schema validator.
"""

from __future__ import annotations

from typing import Any

from .provenance import EVIDENCE_KINDS, WKWEBVIEW_CAVEAT

EVIDENCE_SCHEMA = "dsh.client-half-evidence/v1"
REPORT_SCHEMA = "dsh.client-half-report/v1"
SCENARIO_SCHEMA = "dsh.client-half-scenarios/v1"
RUN_MANIFEST_SCHEMA = "dsh.client-half-run/v1"

SIDES = {"oracle", "native"}
SLOT_STATES = {"registered", "rendered", "hidden", "failed", "unhosted", "mounting", "unknown"}
HOSTING_STATES = {"hosted", "unhosted", "unknown"}
ROW_STATUSES = {
    "match",
    "match_limited",
    "content_mismatch",
    "state_mismatch",
    "order_mismatch",
    "missing_in_native",
    "missing_in_oracle",
    "not_comparable",
}
STRUCTURAL_VERDICTS = {"match", "match_limited", "mismatch", "not_comparable"}
VISUAL_VERDICTS = {"manual_review_required", "not_comparable"}
OVERALL_VERDICTS = {"mismatch", "manual_review_required", "not_comparable"}


class SchemaError(ValueError):
    """Raised when a harness document violates its minimal contract."""


def _fail(errors: list[str]) -> None:
    if errors:
        raise SchemaError("; ".join(errors))


def _is_string_list(value: Any) -> bool:
    return isinstance(value, list) and all(isinstance(item, str) for item in value)


def validate_evidence(doc: dict[str, Any]) -> None:
    """Validate the canonical evidence shape used by the comparator."""

    errors: list[str] = []
    if not isinstance(doc, dict):
        raise SchemaError("evidence document must be an object")
    if doc.get("schema") != EVIDENCE_SCHEMA:
        errors.append(f"schema must be {EVIDENCE_SCHEMA}")
    if doc.get("side") not in SIDES:
        errors.append("side must be oracle or native")
    if not isinstance(doc.get("scenario"), dict):
        errors.append("scenario must be an object")
    if not isinstance(doc.get("app"), dict):
        errors.append("app must be an object")
    if not isinstance(doc.get("capture_provenance"), list):
        errors.append("capture_provenance must be an array")
    else:
        for index, record in enumerate(doc["capture_provenance"]):
            if not isinstance(record, dict):
                errors.append(f"capture_provenance[{index}] must be an object")
            elif record.get("kind") not in EVIDENCE_KINDS:
                errors.append(f"capture_provenance[{index}].kind is unsupported")
    visual = doc.get("visual_evidence")
    if not isinstance(visual, dict):
        errors.append("visual_evidence must be an object")
    elif doc.get("side") == "native" and visual.get("capture_plane_caveat") != WKWEBVIEW_CAVEAT:
        errors.append("native visual_evidence must carry the exact WKWebView/GPUI capture-plane caveat")
    if not isinstance(doc.get("slots"), list):
        errors.append("slots must be an array")
    else:
        for index, entry in enumerate(doc["slots"]):
            if not isinstance(entry, dict):
                errors.append(f"slots[{index}] must be an object")
                continue
            if not isinstance(entry.get("slot"), str) or not entry.get("slot"):
                errors.append(f"slots[{index}].slot must be a non-empty string")
            if entry.get("state", "unknown") not in SLOT_STATES:
                errors.append(f"slots[{index}].state is unsupported")
            if entry.get("hosting", "unknown") not in HOSTING_STATES:
                errors.append(f"slots[{index}].hosting is unsupported")
            if "content" in entry and not isinstance(entry["content"], dict):
                errors.append(f"slots[{index}].content must be an object")
    if not isinstance(doc.get("unhosted_slots"), list):
        errors.append("unhosted_slots must be an array")
    if not isinstance(doc.get("theme"), dict):
        errors.append("theme must be an object")
    if not isinstance(doc.get("client_half"), dict):
        errors.append("client_half must be an object")
    if not isinstance(doc.get("redaction"), dict) or doc["redaction"].get("applied") is not True:
        errors.append("redaction.applied must be true")
    _fail(errors)


def validate_report(doc: dict[str, Any]) -> None:
    """Validate a comparison report, including the scaffold's no-pass rule."""

    errors: list[str] = []
    if not isinstance(doc, dict):
        raise SchemaError("comparison report must be an object")
    if doc.get("schema") != REPORT_SCHEMA:
        errors.append(f"schema must be {REPORT_SCHEMA}")
    if doc.get("structural_verdict") not in STRUCTURAL_VERDICTS:
        errors.append("structural_verdict is unsupported")
    if doc.get("visual_verdict") not in VISUAL_VERDICTS:
        errors.append("visual_verdict is unsupported")
    if doc.get("overall_verdict") not in OVERALL_VERDICTS:
        errors.append("overall_verdict is unsupported or illegally claims a pass")
    if doc.get("overall_verdict") == "pass":
        errors.append("the scaffold never emits pass")
    if not isinstance(doc.get("summary"), dict):
        errors.append("summary must be an object")
    if not isinstance(doc.get("rows"), list):
        errors.append("rows must be an array")
    else:
        for index, row in enumerate(doc["rows"]):
            if not isinstance(row, dict):
                errors.append(f"rows[{index}] must be an object")
            elif row.get("status") not in ROW_STATUSES:
                errors.append(f"rows[{index}].status is unsupported")
    if not _is_string_list(doc.get("provenance_warnings", [])):
        errors.append("provenance_warnings must be an array of strings")
    _fail(errors)


def validate_scenario_catalog(doc: dict[str, Any]) -> None:
    """Validate the scenario catalog and reject scaffolded pass claims."""

    errors: list[str] = []
    if not isinstance(doc, dict):
        raise SchemaError("scenario catalog must be an object")
    if doc.get("schema") != SCENARIO_SCHEMA:
        errors.append(f"schema must be {SCENARIO_SCHEMA}")
    if doc.get("capture_caveat") != WKWEBVIEW_CAVEAT:
        errors.append("scenario catalog must carry the exact WKWebView/GPUI capture-plane caveat")
    scenarios = doc.get("scenarios")
    if not isinstance(scenarios, list) or not scenarios:
        errors.append("scenarios must be a non-empty array")
    else:
        for index, scenario in enumerate(scenarios):
            if not isinstance(scenario, dict):
                errors.append(f"scenarios[{index}] must be an object")
                continue
            if not scenario.get("id"):
                errors.append(f"scenarios[{index}].id is required")
            if scenario.get("status") not in {"planned", "not_run", "blocked"}:
                errors.append(f"scenarios[{index}].status must remain planned/not_run/blocked in the scaffold")
            for row in scenario.get("rows", []) if isinstance(scenario.get("rows"), list) else []:
                if isinstance(row, dict) and row.get("status") == "pass":
                    errors.append(f"scenarios[{index}] contains a pass row, which the scaffold forbids")
    _fail(errors)


def validate_document(doc: dict[str, Any]) -> str:
    """Validate a document by its schema marker and return the schema name."""

    schema = doc.get("schema") if isinstance(doc, dict) else None
    if schema == EVIDENCE_SCHEMA:
        validate_evidence(doc)
    elif schema == REPORT_SCHEMA:
        validate_report(doc)
    elif schema == SCENARIO_SCHEMA:
        validate_scenario_catalog(doc)
    else:
        raise SchemaError(f"unsupported schema marker: {schema!r}")
    return str(schema)
