#!/usr/bin/env python3
"""Self-contained consistency checks for the SDK/ACP compatibility artifacts.

The validator intentionally uses only the Python standard library. It does not
compile or import the rewrite; it checks that the machine-readable inventory
and golden fixture catalog are internally coherent and safe to feed to a future
wire-compatibility harness.
"""
from __future__ import annotations

import argparse
import base64
import csv
import json
import re
import sys
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
CANONICAL_B64 = re.compile(r"^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?$")
CURSOR_CHARS = re.compile(r"^[A-Za-z0-9_-]+$")
REQ_TS_ID = re.compile(r"^req_[0-9a-f]{32}$")


def fail(errors: list[str], message: str) -> None:
    errors.append(message)


def load_json(path: Path, errors: list[str]) -> Any:
    try:
        return json.loads(path.read_text())
    except Exception as exc:  # noqa: BLE001 - exact exception is reported in text
        fail(errors, f"{path.name}: unreadable JSON: {exc}")
        return None


def is_object(value: Any) -> bool:
    return isinstance(value, dict)


def jsonrpc_kind(frame: Any) -> str:
    if not is_object(frame):
        return "invalid"
    has_id = isinstance(frame.get("id"), (str, int)) and not isinstance(frame.get("id"), bool)
    has_method = isinstance(frame.get("method"), str)
    if frame.get("jsonrpc") != "2.0":
        return "invalid"
    if has_id and has_method:
        return "request"
    if has_id:
        if ("result" in frame) != ("error" in frame):
            return "response"
        return "invalid"
    if has_method:
        return "notification"
    return "invalid"


def ndjson_single_line(value: Any) -> bool:
    encoded = json.dumps(value, separators=(",", ":"), ensure_ascii=False)
    return "\n" not in encoded and "\r" not in encoded


def collect_methods(sdk: dict[str, Any], acp: dict[str, Any]) -> dict[str, set[str]]:
    methods = {"dsh-sdk": set(), "acp": set()}
    for section in ("clientToServerMethods", "serverToClientRequests", "serverToClientNotifications"):
        for entry in sdk.get(section, []):
            if isinstance(entry.get("method"), str):
                methods["dsh-sdk"].add(entry["method"])
    for entry in acp.get("implementedAgentMethods", []):
        if isinstance(entry.get("method"), str):
            methods["acp"].add(entry["method"])
    for entry in acp.get("emittedClientMethods", []):
        if isinstance(entry.get("method"), str):
            methods["acp"].add(entry["method"])
    return methods


def validate_evidence(value: Any, path: str, errors: list[str]) -> None:
    if not isinstance(value, list):
        fail(errors, f"{path}: evidence is not a list")
        return
    for index, item in enumerate(value):
        where = f"{path}.evidence[{index}]"
        if not is_object(item):
            fail(errors, f"{where}: not an object")
            continue
        for key in ("path", "lines", "symbol", "fact"):
            if not isinstance(item.get(key), str) or not item[key]:
                fail(errors, f"{where}.{key}: missing non-empty string")


def walk_evidence(value: Any, path: str, errors: list[str]) -> None:
    if isinstance(value, dict):
        if "evidence" in value:
            validate_evidence(value["evidence"], path, errors)
        for key, child in value.items():
            if key != "evidence":
                walk_evidence(child, f"{path}.{key}", errors)
    elif isinstance(value, list):
        for index, child in enumerate(value):
            walk_evidence(child, f"{path}[{index}]", errors)


def validate_inventory(inv: dict[str, Any], errors: list[str]) -> None:
    if inv.get("schemaVersion") != 1:
        fail(errors, "compatibility-inventory.json: schemaVersion must be 1")
    facts = inv.get("verifiedFacts")
    if not is_object(facts):
        fail(errors, "compatibility-inventory.json: missing verifiedFacts object")
        return
    sdk = facts.get("dshSdk")
    acp = facts.get("acp")
    if not is_object(sdk) or not is_object(acp):
        fail(errors, "compatibility-inventory.json: missing dshSdk/acp facts")
        return

    expected_methods = {
        "initialize", "session/prompt", "session/query", "session/resume", "session/wait",
        "session/working-directory/get", "session/working-directory/set", "shutdown",
    }
    actual_methods = {entry.get("method") for entry in sdk.get("clientToServerMethods", [])}
    if actual_methods != expected_methods:
        fail(errors, f"sdk methods mismatch: expected {sorted(expected_methods)}, got {sorted(actual_methods)}")
    expected_notifications = {
        "user-question.cancelled", "session.event", "session.status", "session.query.completed",
        "subagent.started", "subagent.finished",
    }
    actual_notifications = {entry.get("method") for entry in sdk.get("serverToClientNotifications", [])}
    if actual_notifications != expected_notifications:
        fail(errors, f"sdk notifications mismatch: expected {sorted(expected_notifications)}, got {sorted(actual_notifications)}")

    if sdk.get("wire", {}).get("malformedLineBehavior") != "malformed JSON lines are ignored; no parse-error response":
        fail(errors, "sdk malformed-line requirement drifted")
    if acp.get("dependency", {}).get("version") != "1.4.0" or acp.get("dependency", {}).get("protocolVersion") != 1:
        fail(errors, "ACP dependency/version contract drifted")
    if acp.get("initializeContract", {}).get("agentInfo") != {"name": "deepseek-harness-acp", "version": "0.0.1"}:
        fail(errors, "ACP stable agentInfo drifted")
    if acp.get("stopReasonMapping", {}).get("max-tokens") != "max_tokens":
        fail(errors, "ACP max-tokens stop mapping missing")

    schema_extracts = acp.get("schemaExtracts")
    if not is_object(schema_extracts):
        fail(errors, "ACP schemaExtracts missing")
    else:
        required_defs = {
            "InitializeRequest", "InitializeResponse", "NewSessionRequest", "PromptRequest", "PromptResponse",
            "SessionNotification", "SessionUpdate", "ContentBlock", "McpServer", "SessionConfigOption",
            "RequestPermissionRequest", "RequestPermissionResponse", "StopReason",
        }
        missing = sorted(required_defs - set(schema_extracts))
        if missing:
            fail(errors, f"ACP schemaExtracts missing definitions: {missing}")
        for method_entry in acp.get("implementedAgentMethods", []):
            request_def = method_entry.get("requestDef")
            if request_def in schema_extracts:
                xmethod = schema_extracts[request_def].get("x-method")
                if xmethod != method_entry.get("method"):
                    fail(errors, f"ACP {method_entry.get('method')}: schema x-method mismatch {xmethod!r}")
        stop_consts = {
            variant.get("const")
            for variant in schema_extracts.get("StopReason", {}).get("oneOf", [])
            if isinstance(variant, dict)
        }
        if not {"end_turn", "max_tokens", "cancelled"}.issubset(stop_consts):
            fail(errors, f"ACP StopReason schema lacks required constants: {sorted(stop_consts)}")

    walk_evidence(inv, "inventory", errors)
    if not isinstance(inv.get("inference"), list) or not inv["inference"]:
        fail(errors, "inventory must explicitly separate inference in a non-empty inference list")


def validate_fixture(fixture: dict[str, Any], methods: dict[str, set[str]], errors: list[str]) -> None:
    fid = fixture.get("id")
    if not isinstance(fid, str) or not fid:
        fail(errors, "fixture missing non-empty id")
        fid = "<unknown>"
    protocol = fixture.get("protocol")
    if protocol not in {"dsh-sdk", "acp"}:
        fail(errors, f"{fid}: protocol must be dsh-sdk or acp")
    method = fixture.get("method")
    if method is not None and protocol in methods and method not in methods[protocol]:
        fail(errors, f"{fid}: method {method!r} is not declared in inventory for {protocol}")
    frame = fixture.get("frame")
    kind = jsonrpc_kind(frame)
    if kind == "invalid":
        fail(errors, f"{fid}: malformed JSON-RPC frame")
    if not ndjson_single_line(frame):
        fail(errors, f"{fid}: frame does not serialize as one NDJSON line")
    if method is not None and frame.get("method") != method:
        fail(errors, f"{fid}: fixture method metadata {method!r} differs from frame method {frame.get('method')!r}")
    direction = fixture.get("direction", "")
    if kind == "request" and "->" not in direction:
        fail(errors, f"{fid}: request fixture lacks direction")
    if "invalid" in fixture.get("checks", []) and "valid" in fixture.get("checks", []):
        fail(errors, f"{fid}: checks cannot contain both valid and invalid")

    if fid == "sdk.initialize.request":
        request_id = frame.get("id")
        if not isinstance(request_id, str) or not REQ_TS_ID.fullmatch(request_id):
            fail(errors, f"{fid}: id does not match TypeScript req_<32 hex> shape")
    if "canonical_base64" in fixture.get("checks", []):
        blocks = frame.get("params", {}).get("contentBlocks", frame.get("params", {}).get("prompt", []))
        for block in blocks if isinstance(blocks, list) else []:
            if isinstance(block, dict) and block.get("type") == "image" and not CANONICAL_B64.fullmatch(str(block.get("data", ""))):
                fail(errors, f"{fid}: image data is not canonical base64")
    if fid == "acp.prompt.image_ws_base64.invalid" and "\\n" not in json.dumps(frame):
        fail(errors, f"{fid}: whitespace-base64 negative fixture lost its newline")
    if "canonical_cursor" in fixture.get("checks", []):
        cursor = frame.get("result", {}).get("nextCursor")
        if not isinstance(cursor, str) or not CURSOR_CHARS.fullmatch(cursor):
            fail(errors, f"{fid}: cursor characters invalid")
        else:
            try:
                padded = cursor + "=" * (-len(cursor) % 4)
                decoded = json.loads(base64.urlsafe_b64decode(padded.encode()).decode())
                compact = json.dumps(decoded, separators=(",", ":"))
                canonical = base64.urlsafe_b64encode(compact.encode()).decode().rstrip("=")
                if canonical != cursor or not (isinstance(decoded, list) and len(decoded) == 2):
                    fail(errors, f"{fid}: cursor is not canonical compact base64url JSON pair")
            except Exception as exc:  # noqa: BLE001
                fail(errors, f"{fid}: cursor does not decode: {exc}")
    if "permission_exact_shape" in fixture.get("checks", []):
        options = frame.get("params", {}).get("options", [])
        got = [(item.get("optionId"), item.get("kind")) for item in options if isinstance(item, dict)]
        if got != [("allow-once", "allow_once"), ("reject-once", "reject_once")]:
            fail(errors, f"{fid}: exact bridge permission options drifted: {got!r}")


def validate_fixtures(fixtures_doc: dict[str, Any], inv: dict[str, Any], errors: list[str]) -> None:
    fixtures = fixtures_doc.get("fixtures")
    if not isinstance(fixtures, list) or not fixtures:
        fail(errors, "fixtures.json: missing non-empty fixtures list")
        return
    ids = [item.get("id") for item in fixtures if isinstance(item, dict)]
    duplicates = sorted({fid for fid in ids if ids.count(fid) > 1})
    if duplicates:
        fail(errors, f"fixtures.json: duplicate ids {duplicates}")
    facts = inv.get("verifiedFacts", {}) if isinstance(inv, dict) else {}
    methods = collect_methods(facts.get("dshSdk", {}), facts.get("acp", {}))
    for fixture in fixtures:
        if isinstance(fixture, dict):
            validate_fixture(fixture, methods, errors)
        else:
            fail(errors, "fixtures.json: fixture entry is not an object")
    protocols = {item.get("protocol") for item in fixtures if isinstance(item, dict)}
    if protocols != {"dsh-sdk", "acp"}:
        fail(errors, f"fixtures.json: expected both protocol catalogs, got {sorted(protocols)}")


def validate_matrix(path: Path, errors: list[str]) -> None:
    try:
        rows = list(csv.DictReader(path.open(newline="")))
    except Exception as exc:  # noqa: BLE001
        fail(errors, f"{path.name}: unreadable CSV: {exc}")
        return
    if not rows:
        fail(errors, f"{path.name}: no requirement rows")
        return
    required = {"requirement_id", "surface", "requirement", "severity", "evidence"}
    if set(rows[0]) != required:
        fail(errors, f"{path.name}: header mismatch {sorted(rows[0])}")
    ids = [row.get("requirement_id", "") for row in rows]
    duplicates = sorted({rid for rid in ids if rid and ids.count(rid) > 1})
    if duplicates:
        fail(errors, f"{path.name}: duplicate requirement ids {duplicates}")
    for index, row in enumerate(rows, 2):
        for key in sorted(required):
            if not row.get(key):
                fail(errors, f"{path.name}:{index}: missing {key}")
        if row.get("severity") not in {"must", "should", "may"}:
            fail(errors, f"{path.name}:{index}: invalid severity {row.get('severity')!r}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inventory", type=Path, default=HERE / "compatibility-inventory.json")
    parser.add_argument("--fixtures", type=Path, default=HERE / "fixtures.json")
    parser.add_argument("--matrix", type=Path, default=HERE / "requirements-matrix.csv")
    args = parser.parse_args()
    errors: list[str] = []
    inv = load_json(args.inventory, errors)
    fixtures_doc = load_json(args.fixtures, errors)
    if isinstance(inv, dict):
        validate_inventory(inv, errors)
    if isinstance(fixtures_doc, dict) and isinstance(inv, dict):
        validate_fixtures(fixtures_doc, inv, errors)
    validate_matrix(args.matrix, errors)
    if errors:
        for error in errors:
            print(f"ERROR: {error}", file=sys.stderr)
        return 1
    print(f"ok: {args.inventory.name} and {args.fixtures.name} are internally consistent")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
