"""Oracle/native result normalization for goal 10.5 client-half parity.

The input formats here are intentionally driver-friendly rather than tied to
one not-yet-written driver.  They accept the shapes the existing app already
emits (`pluginSurfaces` and `pluginUnhosted` in native diagnostics), bridge
catalog rows (`slot`, `key`, `id`, `label`, `order`, `module`), and simple
oracle DOM probe rows.  Output is the canonical redacted evidence document in
`schema/client-half-evidence.schema.json`.
"""

from __future__ import annotations

import copy
import hashlib
import json
from datetime import datetime, timezone
from typing import Any, Iterable, Optional

from .provenance import (
    CAPTURE_KINDS,
    VISUAL_AUTHORITY_POLICY,
    WKWEBVIEW_CAVEAT,
    capture_record,
    coerce_capture,
    dedupe_records,
    is_visual_reference,
)
from .redact import REDACTION_POLICY, redact_json
from .schema import EVIDENCE_SCHEMA, validate_evidence


def utc_now_iso() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds").replace("+00:00", "Z")


def sha256_text(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def collapse_text(value: Any) -> str:
    return " ".join(str(value).split())


def normalize_timestamp(value: Any) -> Optional[str]:
    """Normalize epoch seconds/milliseconds or an ISO-ish string to text."""

    if value is None or value == "":
        return None
    if isinstance(value, (int, float)):
        seconds = float(value)
        # Goal-9 probes use JavaScript millisecond epochs.  Values above
        # 1e11 are far in the future when interpreted as seconds, so treat
        # them as milliseconds.
        if abs(seconds) > 100_000_000_000:
            seconds /= 1000.0
        return datetime.fromtimestamp(seconds, timezone.utc).isoformat(timespec="seconds").replace("+00:00", "Z")
    text = str(value).strip()
    if not text:
        return None
    try:
        return normalize_timestamp(float(text))
    except ValueError:
        return text


def _first(mapping: dict[str, Any], *keys: str) -> Any:
    for key in keys:
        if key in mapping and mapping[key] is not None:
            return mapping[key]
    return None


def _rows(value: Any) -> Iterable[dict[str, Any]]:
    if isinstance(value, list):
        for row in value:
            if isinstance(row, dict):
                yield row
    elif isinstance(value, dict):
        for row in value.values():
            if isinstance(row, dict):
                yield row


def _parse_content(value: Any) -> Optional[dict[str, Any]]:
    if isinstance(value, dict):
        return value
    if not isinstance(value, str):
        return None
    text = value.strip()
    if not text or not text.startswith("{"):
        return None
    try:
        parsed = json.loads(text)
    except json.JSONDecodeError:
        return None
    return parsed if isinstance(parsed, dict) else None


def _canonical_state(value: Any, default: str) -> str:
    if value is None:
        return default
    state = str(value).strip().lower().replace("-", "_")
    if state in {"active", "ready", "shared", "visible", "attached", "rendered"}:
        return "rendered"
    if state in {"registered", "cataloged", "catalogued"}:
        return "registered"
    if state in {"hidden", "invisible", "not_visible"}:
        return "hidden"
    if state in {"failed", "error", "errored", "exception"}:
        return "failed"
    if state == "unhosted":
        return "unhosted"
    if state == "mounting":
        return "mounting"
    return "unknown"


def _canonical_hosting(value: Any, default: str) -> str:
    if value is None:
        return default
    hosting = str(value).strip().lower().replace("-", "_")
    if hosting in {"hosted", "mapped", "rendered"}:
        return "hosted"
    if hosting in {"unhosted", "pending", "wrapper"}:
        return "unhosted"
    return "unknown"


def _rect(value: Any) -> Optional[list[float]]:
    if isinstance(value, dict):
        keys = ("x", "y", "width", "height")
        if all(key in value for key in keys):
            try:
                return [float(value[key]) for key in keys]
            except (TypeError, ValueError):
                return None
    if isinstance(value, (list, tuple)) and len(value) == 4:
        try:
            return [float(item) for item in value]
        except (TypeError, ValueError):
            return None
    return None


def _size(value: Any) -> Optional[list[float]]:
    if isinstance(value, dict):
        if "width" in value and "height" in value:
            try:
                return [float(value["width"]), float(value["height"])]
            except (TypeError, ValueError):
                return None
    if isinstance(value, (list, tuple)) and len(value) == 2:
        try:
            return [float(item) for item in value]
        except (TypeError, ValueError):
            return None
    return None


def _descriptor_summary(parsed: Optional[dict[str, Any]]) -> Optional[dict[str, Any]]:
    if not isinstance(parsed, dict):
        return None
    summary: dict[str, Any] = {}
    for key in ("kind", "slot", "key", "id", "tabKind", "only"):
        value = parsed.get(key)
        if isinstance(value, (str, int, float, bool)):
            summary[key] = value
    return summary or None


def _content_block(row: dict[str, Any], parsed: Optional[dict[str, Any]] = None) -> dict[str, Any]:
    """Normalize content evidence without inventing render claims.

    Native surface `content` is a bridge descriptor, not rendered text.  It is
    preserved as a small descriptor only; text/hash fields are populated only
    when a probe actually measured text or HTML.
    """

    existing = row.get("content") if isinstance(row.get("content"), dict) else {}
    content: dict[str, Any] = copy.deepcopy(existing)
    text = _first(row, "text", "innerText", "contentText", "visibleText")
    if text is None:
        text = existing.get("text")
    if text is not None:
        normalized = collapse_text(text)
        content["text"] = normalized
        content["text_length"] = len(normalized)
        # This hash is computed after redaction by normalize_evidence.
        content["text_sha256"] = sha256_text(normalized)
    html = _first(row, "html", "innerHTML", "outerHTML")
    if html is None:
        html = existing.get("html")
    if html is not None:
        html_text = str(html)
        content["html"] = html_text
        content["html_sha256"] = sha256_text(html_text)
    visible = row.get("visible", existing.get("visible"))
    if isinstance(visible, bool):
        content["visible"] = visible
    bounds = _rect(_first(row, "bounds", "rect", "boundingRect"))
    if bounds is None:
        bounds = _rect(existing.get("bounds"))
    if bounds is not None:
        content["bounds"] = bounds
    measured = _size(row.get("measured"))
    if measured is None:
        measured = _size(existing.get("measured"))
    if measured is not None:
        content["measured"] = measured
    descriptor = _descriptor_summary(parsed)
    if descriptor is not None:
        content["descriptor"] = descriptor
    return content


def _evidence(kind: str, path: Optional[str] = None) -> dict[str, Any]:
    record = capture_record(kind, path=path)
    return {key: record[key] for key in ("kind", "path") if key in record}


def _copy_optional(target: dict[str, Any], source: dict[str, Any], names: Iterable[str]) -> None:
    for name in names:
        value = source.get(name)
        if value is not None:
            target[name] = value


def normalize_generic_slot(
    row: dict[str, Any],
    *,
    probe_kind: str,
    default_state: str = "registered",
    default_hosting: str = "unknown",
) -> Optional[dict[str, Any]]:
    """Normalize one catalog/DOM-like slot row."""

    parsed = _parse_content(row.get("content"))
    slot = row.get("slot") or row.get("slotName") or (parsed or {}).get("slot")
    if not slot and (parsed or {}).get("kind") == "settings.section":
        slot = "settings.section"
    if not slot:
        return None
    key = row.get("key", (parsed or {}).get("key"))
    if key is None and slot == "settings.section":
        key = row.get("section_id", row.get("sectionId", (parsed or {}).get("id")))
    entry: dict[str, Any] = {
        "slot": str(slot),
        "state": _canonical_state(row.get("state"), default_state),
        "hosting": _canonical_hosting(row.get("hosting"), default_hosting),
        "content": _content_block(row, parsed),
        "evidence": [],
    }
    if key is not None:
        entry["key"] = str(key)
    entry_id = _first(row, "entry_id", "entryId", "id")
    if entry_id is not None:
        entry["entry_id"] = str(entry_id)
    _copy_optional(entry, row, ("module", "label", "dispatch", "scope", "owner", "unhosted"))
    if "order" in row and isinstance(row["order"], (int, float)):
        entry["order"] = row["order"]
    existing_evidence = row.get("evidence")
    if isinstance(existing_evidence, list):
        entry["evidence"].extend(item for item in existing_evidence if isinstance(item, dict))
    entry["evidence"].append(_evidence(probe_kind, row.get("probe_path") or row.get("probePath")))
    deduped = []
    seen = set()
    for item in entry["evidence"]:
        marker = json.dumps(item, sort_keys=True)
        if marker not in seen:
            deduped.append(item)
            seen.add(marker)
    entry["evidence"] = deduped
    return entry


def normalize_native_surface(row: dict[str, Any]) -> Optional[dict[str, Any]]:
    """Normalize one native diagnostic `pluginSurfaces` row.

    Current native diagnostics use `id` for the surface view, not for the
    plugin entry, so `id` becomes `surface_id` and never an entry identity.
    """

    parsed = _parse_content(row.get("content"))
    slot = row.get("slot") or (parsed or {}).get("slot")
    if not slot and (parsed or {}).get("kind") == "settings.section":
        slot = "settings.section"
    if not slot:
        return None
    key = row.get("key", (parsed or {}).get("key"))
    if key is None and slot == "settings.section":
        key = (parsed or {}).get("id")
    entry: dict[str, Any] = {
        "slot": str(slot),
        "state": _canonical_state(row.get("state"), "rendered"),
        "hosting": "hosted",
        "content": _content_block(row, parsed),
        "evidence": [_evidence("native_diagnostic")],
    }
    if key is not None:
        entry["key"] = str(key)
    surface_id = row.get("id")
    if surface_id is not None:
        entry["surface_id"] = str(surface_id)
        entry["content"]["surface_id"] = str(surface_id)
    entry_id = _first(row, "entry_id", "entryId")
    if entry_id is not None:
        entry["entry_id"] = str(entry_id)
    _copy_optional(entry, row, ("module", "label", "dispatch", "scope", "owner"))
    if "order" in row and isinstance(row["order"], (int, float)):
        entry["order"] = row["order"]
    return entry


def normalize_unhosted_slot(row: dict[str, Any], *, probe_kind: str) -> Optional[dict[str, Any]]:
    entry = normalize_generic_slot(
        row,
        probe_kind=probe_kind,
        default_state="unhosted",
        default_hosting="unhosted",
    )
    if entry is None:
        return None
    entry["state"] = "unhosted"
    entry["hosting"] = "unhosted"
    reason = row.get("unhosted") or row.get("reason")
    if reason is not None:
        entry["unhosted"] = str(reason)
    return entry


def _owner(entry: dict[str, Any]) -> Optional[str]:
    value = entry.get("module") or entry.get("entry_id")
    return str(value) if value is not None else None


def _compatible(left: dict[str, Any], right: dict[str, Any]) -> bool:
    if left.get("slot") != right.get("slot"):
        return False
    if (left.get("key") or "") != (right.get("key") or ""):
        return False
    hostings = {left.get("hosting", "unknown"), right.get("hosting", "unknown")}
    if "hosted" in hostings and "unhosted" in hostings:
        return False
    left_owner, right_owner = _owner(left), _owner(right)
    return left_owner is None or right_owner is None or left_owner == right_owner


def _merge_content(target: dict[str, Any], source: dict[str, Any]) -> None:
    for key, value in source.items():
        if key not in target or target[key] in (None, "", [], {}):
            target[key] = value
        elif target[key] != value and key in {"text", "text_sha256", "html", "html_sha256", "visible", "bounds", "measured"}:
            conflicts = target.setdefault("conflicts", [])
            if key not in conflicts:
                conflicts.append(key)


def _merge_entry(target: dict[str, Any], source: dict[str, Any]) -> None:
    for key in ("key", "entry_id", "module", "label", "dispatch", "scope", "owner", "surface_id", "order", "unhosted"):
        if key not in target and key in source:
            target[key] = source[key]
    state_rank = {"unknown": 0, "mounting": 1, "registered": 2, "rendered": 3, "hidden": 4, "failed": 5, "unhosted": 5}
    if state_rank.get(str(source.get("state")), 0) > state_rank.get(str(target.get("state")), 0):
        target["state"] = source["state"]
    if target.get("hosting") == "unknown" and source.get("hosting"):
        target["hosting"] = source["hosting"]
    _merge_content(target.setdefault("content", {}), source.get("content", {}))
    seen = {json.dumps(item, sort_keys=True) for item in target.get("evidence", []) if isinstance(item, dict)}
    for item in source.get("evidence", []):
        if not isinstance(item, dict):
            continue
        marker = json.dumps(item, sort_keys=True)
        if marker not in seen:
            target.setdefault("evidence", []).append(item)
            seen.add(marker)


def merge_slot_entries(entries: Iterable[dict[str, Any]]) -> list[dict[str, Any]]:
    """Merge catalog and surface observations of the same slot registration."""

    merged: list[dict[str, Any]] = []
    for entry in entries:
        candidates = [index for index, existing in enumerate(merged) if _compatible(existing, entry)]
        if len(candidates) == 1:
            _merge_entry(merged[candidates[0]], entry)
        else:
            merged.append(entry)
    return merged


def _extract_slots(raw: dict[str, Any], side: str) -> list[dict[str, Any]]:
    probe_kind = "dom_probe" if side == "oracle" else "native_diagnostic"
    extracted: list[dict[str, Any]] = []
    for key in ("slots", "slotEvidence", "slot_evidence", "clientSlots", "client_slots", "domSlots", "dom_slots"):
        for row in _rows(raw.get(key)):
            default_state = "rendered" if side == "oracle" and any(k in row for k in ("text", "innerText", "visible")) else "registered"
            entry = normalize_generic_slot(
                row,
                probe_kind=probe_kind,
                default_state=default_state,
                default_hosting="hosted",
            )
            if entry is not None:
                extracted.append(entry)
    for key in ("catalog", "pluginCatalog", "plugin_catalog", "bridgeCatalog", "bridge_catalog"):
        for row in _rows(raw.get(key)):
            entry = normalize_generic_slot(
                row,
                probe_kind="bridge_catalog_probe",
                default_state="registered",
                default_hosting="hosted",
            )
            if entry is not None:
                extracted.append(entry)
    if side == "native":
        for key in ("pluginSurfaces", "plugin_surfaces", "surfaces"):
            for row in _rows(raw.get(key)):
                entry = normalize_native_surface(row)
                if entry is not None:
                    extracted.append(entry)
    for key in ("unhosted", "unhostedSlots", "unhosted_slots", "pluginUnhosted", "plugin_unhosted"):
        for row in _rows(raw.get(key)):
            entry = normalize_unhosted_slot(row, probe_kind=probe_kind)
            if entry is not None:
                extracted.append(entry)
    return merge_slot_entries(extracted)


def _extract_provenance(raw: dict[str, Any], side: str, captured_at: str) -> list[dict[str, Any]]:
    records: list[dict[str, Any]] = []
    for key in ("captureProvenance", "capture_provenance", "captures", "artifacts"):
        value = raw.get(key)
        items = value if isinstance(value, list) else [value] if value is not None else []
        for item in items:
            try:
                records.append(coerce_capture(item))
            except ValueError:
                # Invalid provenance must not silently become visual evidence.
                records.append(capture_record("diagnostic_capture", notes=[f"dropped invalid provenance item of type {type(item).__name__}"]))
    keyed = (
        ("osScreenshot", "os_screencapture"),
        ("os_screenshot", "os_screencapture"),
        ("osCapture", "os_screencapture"),
        ("os_capture", "os_screencapture"),
        ("gpuiFrame", "gpui_frame_capture"),
        ("gpui_frame", "gpui_frame_capture"),
        ("gpuiFrameCapture", "gpui_frame_capture"),
        ("frameCapture", "gpui_frame_capture"),
        ("browserScreenshot", "browser_viewport_capture"),
        ("browser_screenshot", "browser_viewport_capture"),
    )
    for key, kind in keyed:
        if key not in raw or raw[key] is None:
            continue
        value = raw[key]
        if isinstance(value, dict):
            item = dict(value)
            item.setdefault("kind", kind)
        else:
            item = {"kind": kind, "path": str(value)}
        records.append(coerce_capture(item, default_kind=kind))
    if raw.get("screenshot") is not None:
        default = "browser_viewport_capture" if side == "oracle" else "diagnostic_capture"
        value = raw["screenshot"]
        item = dict(value) if isinstance(value, dict) else {"path": str(value)}
        item.setdefault("kind", default)
        records.append(coerce_capture(item, default_kind=default))
    for key in ("frameDir", "frame_dir", "gpuiFrameDir", "gpui_frame_dir"):
        if raw.get(key):
            records.append(
                capture_record(
                    "gpui_frame_capture",
                    path=str(raw[key]),
                    notes=["path is a GPUI frame directory; every frame in it is diagnostic-only for WKWebView plugin surfaces"],
                )
            )
    probe_kind = "dom_probe" if side == "oracle" else "native_diagnostic"
    if not any(record.get("kind") == probe_kind for record in records):
        records.insert(
            0,
            capture_record(
                probe_kind,
                captured_at=captured_at,
                notes=["probe provenance inferred by the normalizer; later drivers should provide explicit artifact paths"],
            ),
        )
    for record in records:
        if record.get("captured_at"):
            record["captured_at"] = normalize_timestamp(record["captured_at"])
    return dedupe_records(records)


def _visual_block(records: list[dict[str, Any]], side: str) -> dict[str, Any]:
    captures = [record for record in records if record.get("kind") in CAPTURE_KINDS]
    authoritative = next((record for record in captures if is_visual_reference(record, side)), None)
    return {
        "authoritative_capture": authoritative,
        "reference_captures": captures,
        "capture_plane_caveat": WKWEBVIEW_CAVEAT if side == "native" or any(record.get("kind") == "gpui_frame_capture" for record in captures) else None,
        "visual_authority_policy": VISUAL_AUTHORITY_POLICY,
        "gpui_frame_capture_present": any(record.get("kind") == "gpui_frame_capture" for record in captures),
    }


def _theme_block(raw: dict[str, Any]) -> dict[str, Any]:
    theme_source = raw.get("theme") if isinstance(raw.get("theme"), dict) else {}
    tokens = _first(raw, "themeTokens", "theme_tokens", "cssVariables", "css_variables", "tokens")
    if tokens is None:
        tokens = theme_source.get("tokens")
    normalized_tokens: dict[str, Any] = {}
    if isinstance(tokens, dict):
        for key, value in tokens.items():
            if isinstance(value, (str, int, float, bool)) or value is None:
                normalized_tokens[str(key)] = value.strip() if isinstance(value, str) else value
    theme: dict[str, Any] = {"tokens": normalized_tokens}
    for key in ("mode", "preference", "wallpaper", "fontFamily", "codeFontFamily"):
        value = raw.get(key, theme_source.get(key))
        if value is not None:
            theme[key] = value
    return theme


def _client_half_block(raw: dict[str, Any], override_mode: Optional[str] = None) -> dict[str, Any]:
    source = raw.get("clientHalf") if isinstance(raw.get("clientHalf"), dict) else raw.get("client_half", {})
    if not isinstance(source, dict):
        source = {}
    mode = override_mode or _first(raw, "client_load_mode", "clientLoadMode") or _first(source, "load_mode", "loadMode", "mode")
    block: dict[str, Any] = {
        "load_mode": str(mode) if mode is not None else "unknown",
    }
    applied = _first(source, "applied", "client_applied", "clientApplied")
    if applied is None:
        applied = _first(raw, "clientApplied", "client_applied")
    if isinstance(applied, bool):
        block["applied"] = applied
    for key in ("trigger", "deferral_reason", "deferralReason", "applied_at", "appliedAt"):
        value = source.get(key, raw.get(key))
        if value is not None:
            canonical = "deferral_reason" if key == "deferralReason" else "applied_at" if key == "appliedAt" else key
            block[canonical] = value
    return block


def _collection_block(raw: dict[str, Any]) -> dict[str, Any]:
    source = raw.get("collection") if isinstance(raw.get("collection"), dict) else {}
    probe = raw.get("probe") if isinstance(raw.get("probe"), dict) else {}
    def truth(name: str, camel: str) -> bool:
        value = source.get(name, source.get(camel, probe.get(name, probe.get(camel, False))))
        return bool(value)
    return {
        "slots_complete": truth("slots_complete", "slotsComplete"),
        "theme_complete": truth("theme_complete", "themeComplete"),
        "visual_complete": truth("visual_complete", "visualComplete"),
        "probe_complete": truth("probe_complete", "probeComplete"),
    }


def _scenario_block(
    raw: dict[str, Any],
    scenario: Optional[dict[str, Any]],
    scenario_id: Optional[str],
    row_id: Optional[str],
    plugin_repo: Optional[str],
    plugin_package: Optional[str],
    client_load_mode: Optional[str],
) -> dict[str, Any]:
    block: dict[str, Any] = {}
    if isinstance(raw.get("scenario"), dict):
        block.update(copy.deepcopy(raw["scenario"]))
    if scenario:
        block.update(copy.deepcopy(scenario))
    if scenario_id is not None:
        block["id"] = scenario_id
    if row_id is not None:
        block["row_id"] = row_id
    plugin = block.get("plugin") if isinstance(block.get("plugin"), dict) else {}
    if plugin_repo is not None:
        plugin["repo"] = plugin_repo
    if plugin_package is not None:
        plugin["package"] = plugin_package
    if client_load_mode is not None:
        plugin["client_load_mode"] = client_load_mode
    if plugin:
        block["plugin"] = plugin
    block.setdefault("id", "unspecified-scenario")
    block.setdefault("row_id", "unspecified-row")
    return block


def normalize_evidence(
    raw_input: dict[str, Any],
    side: str,
    *,
    scenario: Optional[dict[str, Any]] = None,
    scenario_id: Optional[str] = None,
    row_id: Optional[str] = None,
    plugin_repo: Optional[str] = None,
    plugin_package: Optional[str] = None,
    client_load_mode: Optional[str] = None,
) -> dict[str, Any]:
    """Normalize oracle or native driver output into canonical evidence.

    The input is redacted before any text digest is computed.  An empty slot
    array is never treated as proof that no slot exists unless the driver set
    `collection.slotsComplete`/`slots_complete` explicitly.
    """

    if side not in {"oracle", "native"}:
        raise ValueError("side must be oracle or native")
    if not isinstance(raw_input, dict):
        raise ValueError("raw evidence must be a JSON object")
    raw = redact_json(copy.deepcopy(raw_input))
    captured_at = normalize_timestamp(_first(raw, "captured_at", "capturedAt", "timestamp", "at")) or utc_now_iso()
    slots = _extract_slots(raw, side)
    unhosted = [copy.deepcopy(entry) for entry in slots if entry.get("hosting") == "unhosted" or entry.get("state") == "unhosted"]
    provenance = _extract_provenance(raw, side, captured_at)
    app = copy.deepcopy(raw.get("app")) if isinstance(raw.get("app"), dict) else {}
    app.setdefault("product", "oracle-web" if side == "oracle" else "dsh-native")
    app.setdefault("side", side)
    notes = [str(note) for note in raw.get("notes", [])] if isinstance(raw.get("notes"), list) else []
    if not slots:
        notes.append("no slot evidence was normalized; empty evidence is not proof of slot absence")
    errors = [str(error) for error in raw.get("errors", [])] if isinstance(raw.get("errors"), list) else []
    document = {
        "schema": EVIDENCE_SCHEMA,
        "side": side,
        "captured_at": captured_at,
        "scenario": _scenario_block(raw, scenario, scenario_id, row_id, plugin_repo, plugin_package, client_load_mode),
        "app": app,
        "client_half": _client_half_block(raw, client_load_mode),
        "collection": _collection_block(raw),
        "capture_provenance": provenance,
        "visual_evidence": _visual_block(provenance, side),
        "slots": slots,
        "unhosted_slots": unhosted,
        "theme": _theme_block(raw),
        "errors": errors,
        "notes": notes,
        "redaction": {
            "applied": True,
            "policy": REDACTION_POLICY,
            "screenshot_pixels_redacted": False,
            "screenshot_review": "required before publication; JSON/log redaction does not alter image pixels",
        },
    }
    validate_evidence(document)
    return document


def normalize_oracle(raw_input: dict[str, Any], **kwargs: Any) -> dict[str, Any]:
    return normalize_evidence(raw_input, "oracle", **kwargs)


def normalize_native(raw_input: dict[str, Any], **kwargs: Any) -> dict[str, Any]:
    return normalize_evidence(raw_input, "native", **kwargs)
