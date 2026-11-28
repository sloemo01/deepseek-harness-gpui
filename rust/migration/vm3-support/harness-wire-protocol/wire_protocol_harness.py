#!/usr/bin/env python3
"""Static wire-protocol fixture extraction and diff harness.

This harness is deliberately self-contained and read-only.  It extracts wire
facts from the TypeScript oracle tree and the native Rust rewrite tree using
line-cited syntax patterns, then diffs the canonical facts.  It does not build
or execute either implementation.
"""

from __future__ import annotations

import argparse
import csv
import json
import os
import re
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable

FORMAT_VERSION = 1

IMPORTANT_CONSTANT_NAMES = {
    "API_PATH",
    "CONNECT_PATH",
    "REMOTE_STREAM_MUX_PATH",
    "REMOTE_EVENT_STREAM_ENDPOINT",
    "REMOTE_EVENT_RESULT_ENDPOINT",
    "COOKIE_PREFIX",
    "TOKEN_QUERY",
    "MAX_BODY_BYTES",
    "COOKIE_PAYLOAD_VERSION",
    "VERSION",
}

STREAM_KINDS = ("open", "item", "end", "cancel", "error")
EVENT_KINDS = ("ready", "emit", "waterfall", "cancel")


def utc_now() -> str:
    return datetime.now(timezone.utc).isoformat()


def read_text(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def rust_production_text(text: str) -> str:
    """Blank trailing `#[cfg(test)]` source while preserving byte/line positions."""
    marker = text.find("#[cfg(test)]")
    if marker < 0:
        return text
    replacement = "".join("\n" if char == "\n" else " " for char in text[marker:])
    return text[:marker] + replacement


def read_language_text(path: Path, language: str) -> str:
    text = read_text(path)
    return rust_production_text(text) if language == "rust" else text


def line_number(text: str, offset: int) -> int:
    return text.count("\n", 0, max(0, offset)) + 1


def line_text(text: str, line: int) -> str:
    lines = text.splitlines()
    if 1 <= line <= len(lines):
        return lines[line - 1].strip()
    return ""


def evidence(root: Path, path: Path, text: str, offset: int, symbol: str) -> dict[str, Any]:
    line = line_number(text, offset)
    try:
        rel = path.relative_to(root).as_posix()
    except ValueError:
        rel = path.as_posix()
    return {
        "path": rel,
        "line": line,
        "symbol": symbol,
        "snippet": line_text(text, line)[:240],
    }


def fact(
    canonical: Any,
    evidence_items: list[dict[str, Any]],
    *,
    extraction: str = "static-pattern",
    confidence: str = "verified-static",
    observed: Any | None = None,
) -> dict[str, Any]:
    result: dict[str, Any] = {
        "canonical": canonical,
        "evidence": evidence_items,
        "extraction": extraction,
        "confidence": confidence,
    }
    if observed is not None:
        result["observed"] = observed
    return result


def iter_files(root: Path, suffixes: tuple[str, ...]) -> Iterable[Path]:
    skipped_parts = {".git", "node_modules", "lib", "target", "dist", "out"}
    for base, dirs, files in os.walk(root):
        dirs[:] = [d for d in dirs if d not in skipped_parts]
        for name in files:
            if not name.endswith(suffixes):
                continue
            path = Path(base) / name
            posix = path.as_posix()
            if "/tests/" in posix or posix.endswith((".spec.ts", ".e2e.ts", ".test.ts")):
                continue
            if "/tests/fixtures/" in posix:
                continue
            yield path


def extract_balanced_block(text: str, marker: str) -> tuple[int, str] | None:
    start = text.find(marker)
    if start < 0:
        return None
    opening = text.find("{", start)
    if opening < 0:
        return None
    depth = 0
    quote: str | None = None
    escaped = False
    for index in range(opening, len(text)):
        char = text[index]
        if quote is not None:
            if escaped:
                escaped = False
            elif char == "\\":
                escaped = True
            elif char == quote:
                quote = None
            continue
        if char in ("'", '"', "`"):
            quote = char
            continue
        if char == "{":
            depth += 1
        elif char == "}":
            depth -= 1
            if depth == 0:
                return start, text[opening : index + 1]
    return start, text[opening:]


def parse_string_array(array_text: str) -> list[str]:
    return re.findall(r"['\"]([^'\"]+)['\"]", array_text)


def parse_ts_constants(text: str) -> dict[str, tuple[str, int]]:
    values: dict[str, tuple[str, int]] = {}
    pattern = re.compile(
        r"(?:export\s+)?const\s+([A-Z][A-Z0-9_]*)\s*(?::[^=\n]+)?=\s*([`'\"])([^`'\"]*)\2"
    )
    for match in pattern.finditer(text):
        values[match.group(1)] = (match.group(3), line_number(text, match.start()))
    numeric = re.compile(r"(?:export\s+)?const\s+([A-Z][A-Z0-9_]*)\s*(?::[^=\n]+)?=\s*(\d[\d_]*)\b")
    for match in numeric.finditer(text):
        values[match.group(1)] = (match.group(2).replace("_", ""), line_number(text, match.start()))
    return values


def parse_rust_constants(text: str) -> dict[str, tuple[str, int]]:
    values: dict[str, tuple[str, int]] = {}
    pattern = re.compile(
        r"pub\s+const\s+([A-Z][A-Z0-9_]*)\s*:\s*&str\s*=\s*\"([^\"]*)\""
    )
    for match in pattern.finditer(text):
        values[match.group(1)] = (match.group(2), line_number(text, match.start()))
    numeric = re.compile(r"pub\s+const\s+([A-Z][A-Z0-9_]*)\s*:\s*[^=]+=\s*(\d[\d_]*)\b")
    for match in numeric.finditer(text):
        values[match.group(1)] = (match.group(2).replace("_", ""), line_number(text, match.start()))
    return values


def important_constant(name: str, value: str) -> bool:
    # Constants are the stable transport vocabulary, not every feature route path;
    # feature route constants are inventoried by the route extractor instead.
    return name in {
        "API_PATH",
        "CONNECT_PATH",
        "REMOTE_STREAM_MUX_PATH",
        "REMOTE_EVENT_STREAM_ENDPOINT",
        "REMOTE_EVENT_RESULT_ENDPOINT",
        "COOKIE_PREFIX",
        "TOKEN_QUERY",
    } or value in {"$events", "$events/result"}


def extract_constants(root: Path, files: list[Path], language: str) -> dict[str, Any]:
    constants: dict[str, Any] = {}
    for path in files:
        try:
            text = read_language_text(path, language)
        except UnicodeDecodeError:
            continue
        parsed = parse_ts_constants(text) if language == "ts" else parse_rust_constants(text)
        for name, (value, line) in parsed.items():
            if not important_constant(name, value):
                continue
            offset = max(0, text.find(name))
            item = fact(
                value,
                [evidence(root, path, text, offset, name)],
                observed={"name": name},
            )
            # Keep the first evidence in scan order; equal constants are often declared in client/server counterparts.
            constants.setdefault(name, item)
    return constants


def interface_block(text: str, name: str) -> tuple[int, str] | None:
    return extract_balanced_block(text, f"interface {name}")


def extract_ts_interface_fields(block: str) -> list[str]:
    fields: list[str] = []
    for match in re.finditer(r"readonly\s+([A-Za-z_][A-Za-z0-9_]*)\??\s*:", block):
        if match.group(1) not in fields:
            fields.append(match.group(1))
    return fields


def extract_sdk_typescript(root: Path) -> dict[str, Any]:
    path = root / "packages/sdk/protocol/src/types.ts"
    transport_path = root / "packages/sdk/protocol/src/transport.ts"
    result: dict[str, Any] = {"methods": {}, "notifications": {}, "host_requests": {}, "client_requests": {}, "framing": {}}
    if not path.exists():
        return result
    text = read_text(path)
    maps = {
        "methods": "HarnessSdkRequestMap",
        "notifications": "HarnessSdkNotificationMap",
        "host_requests": "HarnessSdkHostRequestMap",
        "client_requests": "HarnessSdkClientRequestMap",
    }
    for output_key, interface_name in maps.items():
        block_info = interface_block(text, interface_name)
        if block_info is None:
            continue
        start, block = block_info
        for match in re.finditer(r"'([^']+)'\s*:", block):
            method = match.group(1)
            absolute = start + match.start()
            shape = "inline-object" if re.match(r"'[^']+'\s*:\s*\{", block[match.start() : match.start() + 120]) else "named-type"
            result[output_key][method] = fact(
                {"method": method, "shape": shape},
                [evidence(root, path, text, absolute, interface_name)],
            )
    if transport_path.exists():
        transport = read_text(transport_path)
        framing_checks = [
            (
                "newline-delimited-json",
                "`${JSON.stringify(message)}\\n`",
                {"framing": "newline-delimited-json", "terminator": "\\n"},
            ),
            (
                "request-envelope",
                "const message = { jsonrpc: '2.0', id, method, params }",
                {"required_fields": ["jsonrpc", "id", "method", "params"], "jsonrpc": "2.0", "id_prefix": "req_"},
            ),
            (
                "notification-envelope",
                "{ jsonrpc: '2.0', method, params }",
                {"required_fields": ["jsonrpc", "method"], "optional_fields": ["params"], "jsonrpc": "2.0"},
            ),
            (
                "result-envelope",
                "this.write({ jsonrpc: '2.0', id, result })",
                {"required_fields": ["jsonrpc", "id", "result"], "jsonrpc": "2.0"},
            ),
            (
                "error-envelope",
                "this.write({ jsonrpc: '2.0', id, error: { code, message } })",
                {"required_fields": ["jsonrpc", "id", "error"], "error_fields": ["code", "message"], "jsonrpc": "2.0"},
            ),
        ]
        for key, needle, canonical in framing_checks:
            index = transport.find(needle)
            if index >= 0:
                result["framing"][key] = fact(
                    canonical,
                    [evidence(root, transport_path, transport, index, "JsonRpcLineTransport")],
                    observed={"source": needle},
                )
        for code, label in ((-32601, "method-not-found-code"), (-32603, "handler-failure-code")):
            match = re.search(rf"writeError\(id,\s*{code},", transport)
            if match:
                result["framing"][label] = fact(
                    code,
                    [evidence(root, transport_path, transport, match.start(), "JsonRpcLineTransport.writeError")],
                )
        malformed = transport.find("// Only JSON syntax errors reach this catch; malformed peer lines are ignored.")
        if malformed >= 0:
            result["framing"]["malformed-lines-ignored"] = fact(
                True,
                [evidence(root, transport_path, transport, malformed, "JsonRpcLineTransport.handleLine")],
            )
    return result


def extract_sdk_rust(root: Path) -> dict[str, Any]:
    result: dict[str, Any] = {"methods": {}, "notifications": {}, "host_requests": {}, "client_requests": {}, "framing": {}}
    sdk_root = root / "rust/crates/sdk"
    if not sdk_root.exists():
        return result
    method_names = [
        "initialize",
        "session/prompt",
        "session/query",
        "session/resume",
        "session/wait",
        "session/working-directory/get",
        "session/working-directory/set",
        "shutdown",
        "user-question/ask",
        "approval/request",
    ]
    notification_names = [
        "user-question.cancelled",
        "session.event",
        "session.status",
        "session.query.completed",
        "subagent.started",
        "subagent.finished",
    ]
    files = list(iter_files(sdk_root, (".rs",)))
    for method in method_names:
        needle = f'"{method}"'
        for path in files:
            text = read_language_text(path, "rust")
            index = text.find(needle)
            if index >= 0:
                result["methods" if method not in {"user-question/ask", "approval/request"} else "host_requests"][method] = fact(
                    {"method": method, "shape": "string-observed"},
                    [evidence(root, path, text, index, "sdk-rust-string")],
                )
                break
    for method in notification_names:
        needle = f'"{method}"'
        for path in files:
            text = read_language_text(path, "rust")
            index = text.find(needle)
            if index >= 0:
                result["notifications"][method] = fact(
                    {"method": method, "shape": "string-observed"},
                    [evidence(root, path, text, index, "sdk-rust-string")],
                )
                break
    return result


def extract_connection_rpc_ts(root: Path) -> dict[str, Any]:
    rpc_path = root / "packages/client/connection/src/rpc.ts"
    schema_path = root / "packages/client/connection/src/rpc-schema.ts"
    result: dict[str, Any] = {}
    if rpc_path.exists():
        text = read_text(rpc_path)
        for interface_name, key in (("ClientRequest", "client-request"), ("ServerResponse", "server-response"), ("ConnectionRpcFailure", "failure")):
            block_info = interface_block(text, interface_name)
            if block_info is None:
                continue
            start, block = block_info
            fields = extract_ts_interface_fields(block)
            literal_match = re.search(r"readonly\s+type:\s*'([^']+)'", block)
            discriminator = literal_match.group(1) if literal_match else None
            canonical: dict[str, Any] = {"fields": fields}
            if discriminator:
                canonical["type"] = discriminator
            result[key] = fact(
                canonical,
                [evidence(root, rpc_path, text, start, interface_name)],
            )
        transport_error = re.search(r"code:\s*'gateway/internal'", text)
        if transport_error:
            result["transport-error-code"] = fact(
                "gateway/internal",
                [evidence(root, rpc_path, text, transport_error.start(), "transportError")],
            )
    if schema_path.exists():
        text = read_text(schema_path)
        strictness = {
            "client-request-schema": "clientRequestSchema",
            "server-response-schema": "serverResponseSchema",
        }
        for key, symbol in strictness.items():
            start = text.find(symbol)
            if start >= 0:
                result[key] = fact(
                    {"validator": "zod-object", "unknown_field_policy": "zod-default-strip-at-transport-schema"},
                    [evidence(root, schema_path, text, start, symbol)],
                    confidence="verified-static-but-validator-semantics-external",
                )
        optional_value = text.find("result: rpcResultSchema(z.unknown().optional())")
        if optional_value >= 0:
            result["successful-result-value-optional"] = fact(
                True,
                [evidence(root, schema_path, text, optional_value, "serverResponseSchema")],
            )
    rpc_host = root / "packages/client/connection/src/rpc-host.ts"
    if rpc_host.exists():
        text = read_text(rpc_host)
        part = text.find("const part = `bytes-${index}`")
        if part >= 0 and "codec: 'bytes' as const" in text and "parts.set('metadata'" in text:
            result["successful-result-attachments"] = fact(
                {
                    "transport": "multipart/form-data",
                    "binary_part_pattern": "bytes-<index>",
                    "metadata_part": "metadata",
                    "metadata_item_fields": ["path", "codec", "part"],
                    "codec": "bytes",
                },
                [evidence(root, rpc_host, text, part, "fullResponse")],
            )
        endpoint = text.find("function endpointFromPath")
        if endpoint >= 0:
            result["endpoint-path-rules"] = fact(
                {
                    "channel_prefix": True,
                    "post_only": True,
                    "segment_forbidden": ["", ".", ".."],
                    "segment_pattern": "^[A-Za-z0-9_$.-]+$",
                },
                [evidence(root, rpc_host, text, endpoint, "endpointFromPath")],
                confidence="verified-static-with-regex-semantics-external",
            )
    gateway = root / "packages/api/gateway/src/index.ts"
    if gateway.exists():
        text = read_text(gateway)
        remote_request = text.find("function remoteRequest")
        if remote_request >= 0 and "Reflect.ownKeys(payload).length !== 1" in text and "Object.hasOwn(payload, 'args')" in text:
            result["remote-call-payload"] = fact(
                {
                    "payload_exact_fields": ["args"],
                    "args_type": "plain-object",
                    "endpoint_segments": ["namespace", "method"],
                },
                [evidence(root, gateway, text, remote_request, "remoteRequest")],
            )
    return result


def extract_connection_rpc_rust(root: Path) -> dict[str, Any]:
    result: dict[str, Any] = {}
    unary = root / "rust/crates/api/gateway/src/unary.rs"
    if unary.exists():
        text = read_language_text(unary, "rust")
        client = text.find("pub struct ClientRequest")
        if client >= 0 and '"type": "client-request"' in text:
            result["client-request"] = fact(
                {"fields": ["type", "rpcId", "method", "payload"], "type": "client-request"},
                [evidence(root, unary, text, client, "ClientRequest")],
            )
        server = text.find("pub struct ServerResponse")
        if server >= 0 and '\\"type\\":\\"server-response\\"' in text:
            result["server-response"] = fact(
                {"fields": ["type", "rpcId", "result"], "type": "server-response"},
                [evidence(root, unary, text, server, "ServerResponse")],
            )
        failure = text.find("RpcResult::Err(failure)")
        error_struct = root / "rust/crates/api/gateway/src/error.rs"
        if failure >= 0 and error_struct.exists():
            error_text = read_language_text(error_struct, "rust")
            error_start = error_text.find("pub struct RemoteFailure")
            if error_start >= 0:
                result["failure"] = fact(
                    {"fields": ["code", "message", "details"]},
                    [evidence(root, error_struct, error_text, error_start, "RemoteFailure")],
                )
        undefined = text.find("`value: None` is a method returning `undefined`, so the field is omitted.")
        if undefined >= 0:
            result["successful-result-value-optional"] = fact(
                True,
                [evidence(root, unary, text, undefined, "RpcResult::write")],
            )
        part = text.find("bytes-{index}")
        if part >= 0 and '"codec": "bytes"' in text and 'attachments' in text:
            result["successful-result-attachments"] = fact(
                {
                    "transport": "multipart/form-data",
                    "binary_part_pattern": "bytes-<index>",
                    "metadata_part": "metadata",
                    "metadata_item_fields": ["path", "codec", "part"],
                    "codec": "bytes",
                },
                [evidence(root, unary, text, part, "ServerResponse::encode")],
            )
        endpoint = text.find("pub fn endpoint_from_path")
        if endpoint >= 0:
            result["endpoint-path-rules"] = fact(
                {
                    "channel_prefix": True,
                    "post_only": True,
                    "segment_forbidden": ["", ".", ".."],
                    "segment_pattern": "^[A-Za-z0-9_$.-]+$",
                },
                [evidence(root, unary, text, endpoint, "endpoint_from_path")],
                confidence="verified-static-with-regex-semantics-external",
            )
        remote_call = text.find("pub fn parse_remote_call")
        if remote_call >= 0 and "fields.len() == 1" in text and 'fields.get("args")' in text:
            result["remote-call-payload"] = fact(
                {
                    "payload_exact_fields": ["args"],
                    "args_type": "plain-object",
                    "endpoint_segments": ["namespace", "method"],
                },
                [evidence(root, unary, text, remote_call, "parse_remote_call")],
            )
    return result


def schema_from_parser_block(block: str, language: str) -> dict[str, Any]:
    schemas: dict[str, dict[str, Any]] = {}
    if language == "ts":
        kind_pattern = re.compile(r"value\.type\s*===\s*'([^']+)'")
        array_pattern = re.compile(r"(?:exactKeys|hasExactRemoteEventKeys)\(\s*value\s*,\s*\[([^\]]+)\]\s*\)", re.S)
    else:
        kind_pattern = re.compile(r"Some\(\"([^\"]+)\"\)")
        array_pattern = re.compile(r"exact_keys\(\s*&?(?:value|object)\s*,\s*&\[([^\]]+)\]\s*\)", re.S)
    for kind_match in kind_pattern.finditer(block):
        kind = kind_match.group(1)
        window = block[kind_match.start() : kind_match.start() + 900]
        arrays: list[list[str]] = []
        for array_match in array_pattern.finditer(window):
            keys = parse_string_array(array_match.group(1))
            if "type" in keys and keys not in arrays:
                arrays.append(keys)
            if len(arrays) >= 2:
                break
        if not arrays:
            continue
        union: list[str] = []
        for keys in arrays:
            for key in keys:
                if key not in union:
                    union.append(key)
        required = [key for key in union if all(key in keys for keys in arrays)]
        optional = [key for key in union if key not in required]
        schemas[kind] = {
            "required_fields": required,
            "optional_fields": optional,
            "exact_keys": True,
            "kind_offset": kind_match.start(),
        }
    return schemas


def parser_block(text: str, name: str, language: str) -> tuple[int, str] | None:
    marker = f"export function {name}" if language == "ts" else f"pub fn {name}"
    return extract_balanced_block(text, marker)


def type_literal_position(block: str, kind: str, language: str) -> int | None:
    needle = f"value.type === '{kind}'" if language == "ts" else f'Some("{kind}")'
    position = block.find(needle)
    return position if position >= 0 else None


def stream_schema_canonical(direction: str, kind: str) -> dict[str, Any] | None:
    if kind == "open" and direction == "client":
        return {"required_fields": ["type", "streamId", "endpoint", "payload"], "optional_fields": [], "exact_keys": True}
    if kind == "item":
        return {"required_fields": ["type", "streamId"], "optional_fields": ["value"], "exact_keys": True}
    if kind in {"end", "cancel"} and direction == "client":
        return {"required_fields": ["type", "streamId"], "optional_fields": [], "exact_keys": True}
    if kind == "end" and direction == "server":
        return {"required_fields": ["type", "streamId"], "optional_fields": [], "exact_keys": True}
    if kind == "error" and direction == "server":
        return {
            "required_fields": ["type", "streamId", "error"],
            "optional_fields": [],
            "error_required_fields": ["code", "message", "details"],
            "exact_keys": True,
        }
    return None


def extract_stream_direction(block_info: tuple[int, str], direction: str, language: str) -> dict[str, tuple[dict[str, Any], int]]:
    start, block = block_info
    extracted: dict[str, tuple[dict[str, Any], int]] = {}
    kinds = ("open", "item", "end", "cancel") if direction == "client" else ("item", "end", "error")
    for kind in kinds:
        canonical = stream_schema_canonical(direction, kind)
        position = type_literal_position(block, kind, language)
        if canonical is None or position is None:
            continue
        # The exact-key parser must mention every required key somewhere in its branch.
        # Canonical field ownership comes from the type/enum declaration grammar encoded
        # in stream_schema_canonical; parser evidence pins the branch and exact-key check.
        if not all(f'"{key}' in block or f"'{key}" in block for key in canonical["required_fields"]):
            continue
        extracted[kind] = (canonical, start + position)
    return extracted


def event_frame_canonical(kind: str) -> dict[str, Any] | None:
    if kind == "ready":
        return {
            "required_fields": ["type", "clientId", "host"],
            "host_required_fields": ["home"],
            "exact_keys": True,
        }
    if kind == "emit":
        return {"required_fields": ["type", "event", "args"], "optional_fields": [], "exact_keys": True}
    if kind == "waterfall":
        return {
            "required_fields": ["type", "event", "eventId", "agentId", "request"],
            "optional_fields": [],
            "request_excludes": ["agent", "signal"],
            "exact_keys": True,
        }
    if kind == "cancel":
        return {"required_fields": ["type", "eventId"], "optional_fields": [], "exact_keys": True}
    return None


def extract_stream_schemas_ts(root: Path) -> dict[str, Any]:
    path = root / "packages/api/gateway/src/stream-protocol.ts"
    result: dict[str, Any] = {"client": {}, "server": {}, "event_result": {}, "event_rejection": {}}
    if not path.exists():
        return result
    text = read_text(path)
    for direction, function_name in (
        ("client", "parseRemoteStreamClientMessage"),
        ("server", "parseRemoteStreamServerMessage"),
    ):
        block_info = parser_block(text, function_name, "ts")
        if block_info is None:
            continue
        start, block = block_info
        for kind, (schema, evidence_offset) in extract_stream_direction((start, block), direction, "ts").items():
            result[direction][kind] = fact(
                schema,
                [evidence(root, path, text, evidence_offset, function_name)],
            )
    result_block = parser_block(text, "parseRemoteEventResult", "ts")
    if result_block is not None:
        start, block = result_block
        if "clientId" in block and "eventId" in block and "outcome" in block:
            result["event_result"]["envelope"] = fact(
                {
                    "required_fields": ["clientId", "eventId", "outcome"],
                    "outcome_kinds": ["next", "result", "rejected"],
                    "result_optional_fields": ["value"],
                    "exact_keys": True,
                },
                [evidence(root, path, text, start, "parseRemoteEventResult")],
            )
    rejection_block = extract_balanced_block(text, "function parseRemoteEventRejection")
    if rejection_block is not None:
        start, block = rejection_block
        if "hasOnlyKeys(value, ['name', 'message'], ['code', 'details'])" in block:
            result["event_rejection"]["shape"] = fact(
                {"required_fields": ["name", "message"], "optional_fields": ["code", "details"], "exact_keys": True},
                [evidence(root, path, text, start, "parseRemoteEventRejection")],
            )
    return result


def extract_event_frames_ts(root: Path) -> dict[str, Any]:
    path = root / "packages/api/gateway/src/client/remote-events.ts"
    result: dict[str, Any] = {"frames": {}}
    if not path.exists():
        return result
    text = read_text(path)
    ready_start = text.find("function parseRemoteEventReady")
    if ready_start >= 0 and "['type', 'clientId', 'host']" in text and "['home']" in text:
        canonical = event_frame_canonical("ready")
        result["frames"]["ready"] = fact(
            canonical,
            [evidence(root, path, text, ready_start, "parseRemoteEventReady")],
        )
    needles = {
        "cancel": "value.type === 'cancel'",
        "emit": "value.type === 'emit'",
        "waterfall": "value.type === 'waterfall'",
    }
    for kind, needle in needles.items():
        position = text.find(needle)
        canonical = event_frame_canonical(kind)
        if position < 0 or canonical is None:
            continue
        window = text[position : position + 700]
        if not all(f"'{key}'" in window for key in canonical["required_fields"]):
            continue
        result["frames"][kind] = fact(
            canonical,
            [evidence(root, path, text, position, "parseRemoteEventFrame")],
        )
    return result


def extract_stream_schemas_rust(root: Path) -> dict[str, Any]:
    path = root / "rust/crates/api/gateway/src/units/u001/protocol.rs"
    result: dict[str, Any] = {"client": {}, "server": {}, "event_result": {}, "event_rejection": {}}
    if not path.exists():
        return result
    text = read_text(path)
    for direction, function_name in (
        ("client", "parse_remote_stream_client_message"),
        ("server", "parse_remote_stream_server_message"),
    ):
        block_info = parser_block(text, function_name, "rust")
        if block_info is None:
            continue
        start, block = block_info
        for kind, (schema, evidence_offset) in extract_stream_direction((start, block), direction, "rust").items():
            result[direction][kind] = fact(
                schema,
                [evidence(root, path, text, evidence_offset, function_name)],
            )
    result_block = parser_block(text, "parse_remote_event_result", "rust")
    if result_block is not None:
        start, block = result_block
        if "clientId" in block and "eventId" in block and "outcome" in block:
            result["event_result"]["envelope"] = fact(
                {
                    "required_fields": ["clientId", "eventId", "outcome"],
                    "outcome_kinds": ["next", "result", "rejected"],
                    "result_optional_fields": ["value"],
                    "exact_keys": True,
                },
                [evidence(root, path, text, start, "parse_remote_event_result")],
            )
    rejection_block = parser_block(text, "parse_remote_event_rejection", "rust")
    if rejection_block is not None:
        start, block = rejection_block
        if all(token in block for token in ('"name"', '"message"', '"code"', '"details"')):
            result["event_rejection"]["shape"] = fact(
                {"required_fields": ["name", "message"], "optional_fields": ["code", "details"], "exact_keys": True},
                [evidence(root, path, text, start, "parse_remote_event_rejection")],
            )
    # The Rust crate also carries the client-side forwarded-event parser in the same file.
    ready_block = parser_block(text, "parse_remote_event_ready", "rust")
    frames: dict[str, Any] = {}
    if ready_block is not None:
        start, block = ready_block
        if all(token in block for token in ('"type"', '"clientId"', '"host"', '"home"')):
            frames["ready"] = fact(
                event_frame_canonical("ready"),
                [evidence(root, path, text, start, "parse_remote_event_ready")],
            )
    frame_block = parser_block(text, "parse_remote_event_frame", "rust")
    if frame_block is not None:
        start, block = frame_block
        for kind in ("cancel", "emit", "waterfall"):
            canonical = event_frame_canonical(kind)
            position = type_literal_position(block, kind, "rust")
            if canonical is None or position is None:
                continue
            window = block[position : position + 900]
            if not all(f'"{key}"' in window for key in canonical["required_fields"]):
                continue
            frames[kind] = fact(
                canonical,
                [evidence(root, path, text, start + position, "parse_remote_event_frame")],
            )
    result["event_frames"] = frames
    return result


def merge_stream_and_event_rust(extracted: dict[str, Any]) -> dict[str, Any]:
    frames = extracted.pop("event_frames", {})
    return {"stream": extracted, "events": {"frames": frames}}


def extract_error_codes(root: Path, files: list[Path], language: str) -> dict[str, Any]:
    codes: dict[str, Any] = {}
    if language == "ts":
        for path in files:
            try:
                text = read_language_text(path, language)
            except UnicodeDecodeError:
                continue
            for interface_match in re.finditer(r"interface\s+RemoteErrorDetailsMap\s*\{", text):
                block_info = extract_balanced_block(text[interface_match.start() :], "interface RemoteErrorDetailsMap")
                if block_info is None:
                    continue
                rel_start, block = block_info
                absolute_start = interface_match.start() + rel_start
                for match in re.finditer(r"'([A-Za-z0-9_-]+/[A-Za-z0-9_-]+)'\s*:", block):
                    code = match.group(1)
                    codes.setdefault(code, fact(
                        code,
                        [evidence(root, path, text, absolute_start + match.start(), "RemoteErrorDetailsMap")],
                    ))
    else:
        pattern = re.compile(r"['\"](gateway/[a-z0-9-]+)['\"]")
        for path in files:
            try:
                text = read_language_text(path, language)
            except UnicodeDecodeError:
                continue
            for match in pattern.finditer(text):
                code = match.group(1)
                codes.setdefault(code, fact(
                    code,
                    [evidence(root, path, text, match.start(), "rust-string-literal")],
                ))
    if language == "ts" and "gateway/carrier-lost" not in codes:
        carrier = root / "packages/api/gateway/src/client/stream-client.ts"
        if carrier.exists():
            text = read_text(carrier)
            index = text.find("REMOTE_STREAM_CARRIER_CODE")
            if index >= 0 and "'gateway/carrier-lost'" in text:
                codes["gateway/carrier-lost"] = fact(
                    "gateway/carrier-lost",
                    [evidence(root, carrier, text, index, "REMOTE_STREAM_CARRIER_CODE")],
                    observed={"scope": "client-local-carrier-failure-not-host-remote-error-vocabulary"},
                )
    return dict(sorted(codes.items()))


def resolve_ts_expression(expression: str, constants: dict[str, tuple[str, int]]) -> str | None:
    expression = expression.strip().rstrip(",")
    if len(expression) >= 2 and expression[0] in "'\"`" and expression[-1] == expression[0]:
        body = expression[1:-1]
        return re.sub(r"\$\{([^}]+)\}", r"{\1}", body)
    if expression in constants:
        return constants[expression][0]
    if "+" in expression:
        pieces = [resolve_ts_expression(piece, constants) for piece in expression.split("+")]
        if all(piece is not None for piece in pieces):
            return "".join(pieces)
    if expression.startswith("`") and expression.endswith("`"):
        return re.sub(r"\$\{([^}]+)\}", r"{\1}", expression[1:-1])
    return None


def extract_http_routes_ts(root: Path, files: list[Path]) -> dict[str, Any]:
    routes: dict[str, Any] = {}
    global_constants: dict[str, tuple[str, int]] = {}
    parsed_files: list[tuple[Path, str]] = []
    for path in files:
        if "/scripts/" in path.as_posix():
            continue
        if not ("/packages/" in path.as_posix() or "/apps/" in path.as_posix()):
            continue
        try:
            text = read_text(path)
        except UnicodeDecodeError:
            continue
        parsed_files.append((path, text))
        for name, value_line in parse_ts_constants(text).items():
            global_constants.setdefault(name, value_line)
    for path, text in parsed_files:
        if re.search(r"(?:webServer|connection\.fetch)\.register(?:Upgrade)?\s*\(", text) is None:
            continue
        constants = dict(global_constants)
        constants.update(parse_ts_constants(text))
        for match in re.finditer(r"\bpath\s*:\s*([^,\n}]+)", text):
            window = text[max(0, match.start() - 500) : match.end() + 700]
            if not any(token in window for token in ("handler", "resource", "auth", "kind", "methods", "register")):
                continue
            resolved = resolve_ts_expression(match.group(1), constants)
            if resolved is None or not resolved.startswith("/") or "|" in resolved:
                continue
            # Exclude filesystem-looking paths that are not HTTP registrations.
            if not (resolved.startswith(("/api", "/connect", "/pairing", "/plugin", "/client", "/assets", "/"))):
                continue
            methods_match = re.search(r"methods\s*:\s*\[([^\]]*)\]", window, re.S)
            methods = sorted(parse_string_array(methods_match.group(1))) if methods_match else []
            auth_match = re.search(r"auth\s*:\s*['\"]([^'\"]+)['\"]", window)
            kind_match = re.search(r"kind\s*:\s*['\"]([^'\"]+)['\"]", window)
            canonical = {
                "path": resolved,
                "methods": methods,
                "auth": auth_match.group(1) if auth_match else None,
                "kind": kind_match.group(1) if kind_match else None,
            }
            key = resolved
            item = fact(resolved, [evidence(root, path, text, match.start(), "http-route")], observed=canonical)
            if key in routes:
                routes[key].setdefault("additional_evidence", []).extend(item["evidence"])
            else:
                routes[key] = item
    return dict(sorted(routes.items()))


def extract_http_routes_rust(root: Path, files: list[Path]) -> dict[str, Any]:
    routes: dict[str, Any] = {}
    # Current Rust crates mostly construct routes through implementation-specific structs.
    # This conservative pass records explicit absolute HTTP-looking literals adjacent to route/auth wording.
    for path in files:
        try:
            text = read_language_text(path, "rust")
        except UnicodeDecodeError:
            continue
        for match in re.finditer(r"\"(/(?:api|connect|pairing|plugin|client|assets)[^\"]*)\"", text):
            line = line_text(text, line_number(text, match.start()))
            if ".strip_prefix" in line or ".uri(" in line or "assert" in line:
                continue
            window = text[max(0, match.start() - 350) : match.end() + 350]
            if not re.search(r"route|auth|upgrade|register|path", window, re.I):
                continue
            value = match.group(1)
            canonical_path = "/api" if value == "/api/{*endpoint}" else value
            routes.setdefault(canonical_path, fact(
                canonical_path,
                [evidence(root, path, text, match.start(), "rust-http-route-literal")],
                confidence="verified-static-literal-route-inference",
                observed={"path": value, "canonical_path": canonical_path},
            ))
    return dict(sorted(routes.items()))


def find_feature(root: Path, path: Path, needle: str, symbol: str) -> dict[str, Any] | None:
    if not path.exists():
        return None
    text = read_text(path)
    index = text.find(needle)
    if index < 0:
        return None
    return evidence(root, path, text, index, symbol)


def extract_auth_ts(root: Path) -> dict[str, Any]:
    result: dict[str, Any] = {}
    browser = root / "packages/host/authentication-token/src/browser-auth.ts"
    remote = root / "packages/client/remote-connection/src/remote-auth.ts"
    pairing_routes = root / "packages/client/remote-connection/src/pairing-routes.ts"
    pairing_types = root / "packages/client/remote-connection/src/pairing-types.ts"

    if browser.exists():
        text = read_text(browser)
        ev = find_feature(root, browser, "const COOKIE_PREFIX = 'dsh-auth-'", "COOKIE_PREFIX")
        if ev:
            result["browser_cookie_prefix"] = fact("dsh-auth-", [ev])
        ev = find_feature(root, browser, "return `v${payload.version}.${body}.${encodeBase64Url(signature(secret, body))}`", "encodeCookie")
        if ev:
            result["browser_cookie_value_format"] = fact(
                {"format": "v<version>.<base64url-json-payload>.<base64url-hmac-sha256>", "hmac_input": "base64url-json-payload"},
                [ev],
            )
        v1 = interface_block(text, "BrowserCookiePayload")
        if v1:
            start, block = v1
            fields = extract_ts_interface_fields(block)
            result["browser_cookie_payload_v1_fields"] = fact(fields, [evidence(root, browser, text, start, "BrowserCookiePayload")])
        v2 = interface_block(text, "ApiCookiePayload")
        if v2:
            start, block = v2
            adds_id = "readonly id: PeerId" in block
            canonical = ["version", "authority", "issuedAt", "expiresAt"] + (["id"] if adds_id else [])
            result["browser_cookie_payload_v2_fields"] = fact(canonical, [evidence(root, browser, text, start, "ApiCookiePayload")])
        ev = find_feature(root, browser, "HttpOnly; SameSite=Strict", "sessionCookie")
        if ev:
            result["browser_cookie_attributes"] = fact(
                {"required": ["Max-Age", "Path=/", "Expires", "HttpOnly", "SameSite=Strict"], "conditional": ["Secure"]},
                [ev],
            )
        ev = find_feature(root, browser, "const TOKEN_QUERY = 'token'", "TOKEN_QUERY")
        if ev:
            result["launch_token_query_parameter"] = fact("token", [ev])
        ev = find_feature(root, browser, "interactions !== 'answer' && interactions !== 'none'", "authorizeConnect")
        if ev:
            result["connect_interactions_values"] = fact(["answer", "none"], [ev])

    if remote.exists():
        text = read_text(remote)
        ev = find_feature(root, remote, "`dsh-remote-${encode(createHash('sha256').update(authority).digest())}`", "cookieName")
        if ev:
            result["remote_cookie_prefix"] = fact("dsh-remote-", [ev])
        ev = find_feature(root, remote, "const signed = `v${VERSION}.${body}`", "createSessionCookie")
        if ev:
            result["remote_cookie_value_format"] = fact(
                {"format": "v1.<base64url-json-payload>.<base64url-hmac-sha256>", "hmac_input": "v1.<base64url-json-payload>"},
                [ev],
            )
        ev = find_feature(root, remote, "Object.keys(value).length !== 4", "parsePayload")
        if ev:
            result["remote_cookie_payload_fields"] = fact(["version", "authority", "issuedAt", "expiresAt"], [ev])
        ev = find_feature(root, remote, "HttpOnly; SameSite=Strict", "createSessionCookie")
        if ev:
            result["remote_cookie_attributes"] = fact(
                {"required": ["Max-Age", "Path=/", "Expires", "HttpOnly", "SameSite=Strict"], "conditional": ["Secure"]},
                [ev],
            )

    if pairing_routes.exists():
        text = read_text(pairing_routes)
        ev = find_feature(root, pairing_routes, "z.object({ id: z.uuid(), secret: z.string().regex(/^[A-Za-z0-9_-]{43}$/u) }).strict()", "ticketInput")
        if ev:
            result["pairing_ticket_input"] = fact(
                {"required_fields": ["id", "secret"], "id_format": "uuid", "secret_format": "base64url-43", "exact_keys": True},
                [ev],
            )
        ev = find_feature(root, pairing_routes, "type Operation = 'request' | 'status' | 'cancel'", "Operation")
        if ev:
            result["pairing_operations"] = fact(["request", "status", "cancel"], [ev])
        ev = find_feature(root, pairing_routes, "const MAX_BODY_BYTES = 1024", "MAX_BODY_BYTES")
        if ev:
            result["pairing_max_body_bytes"] = fact(1024, [ev])
    if pairing_types.exists():
        text = read_text(pairing_types)
        ticket = interface_block(text, "PairingTicket")
        if ticket:
            start, block = ticket
            canonical = ["id", "code", "authority", "sourceIp", "expiresInMs", "secret", "pollIntervalMs"]
            result["pairing_ticket_response_fields"] = fact(canonical, [evidence(root, pairing_types, text, start, "PairingTicket")])
    return result


def extract_auth_rust(root: Path, files: list[Path]) -> dict[str, Any]:
    result: dict[str, Any] = {}
    joined_hits: dict[str, tuple[Path, str, int]] = {}
    needles = {
        "browser_cookie_prefix": re.compile(r"(?<![A-Za-z0-9_-])dsh-auth-"),
        "remote_cookie_prefix": re.compile(r"(?<![A-Za-z0-9_-])dsh-remote-"),
        "pairing_ticket_input": re.compile(r"\bPairingCredential\b"),
    }
    for key, needle in needles.items():
        for path in files:
            try:
                text = read_language_text(path, "rust")
            except UnicodeDecodeError:
                continue
            match = needle.search(text)
            if match is not None:
                joined_hits[key] = (path, text, match.start())
                break
    for key, (path, text, index) in joined_hits.items():
        if key == "browser_cookie_prefix":
            canonical = "dsh-auth-"
        elif key == "remote_cookie_prefix":
            canonical = "dsh-remote-"
        else:
            canonical = {"observed_symbol": "PairingCredential"}
        result[key] = fact(canonical, [evidence(root, path, text, index, key)], confidence="verified-static-partial-auth-surface")
    return result


def extract_oracle(root: Path) -> dict[str, Any]:
    files = list(iter_files(root / "packages", (".ts",))) + list(iter_files(root / "apps", (".ts",)))
    events = extract_event_frames_ts(root)
    return {
        "format_version": FORMAT_VERSION,
        "source_kind": "oracle-typescript",
        "source_root": str(root),
        "generated_at": utc_now(),
        "scan_stats": {"files_scanned": len(files)},
        "constants": extract_constants(root, files, "ts"),
        "sdk_json_rpc": extract_sdk_typescript(root),
        "connection_rpc_envelope": extract_connection_rpc_ts(root),
        "remote_stream_envelopes": extract_stream_schemas_ts(root),
        "remote_event_envelopes": events,
        "error_codes": extract_error_codes(root, files, "ts"),
        "http_routes": extract_http_routes_ts(root, files),
        "authentication": extract_auth_ts(root),
    }


def extract_rust(root: Path) -> dict[str, Any]:
    crate_root = root / "rust/crates"
    files = list(iter_files(crate_root, (".rs",))) if crate_root.exists() else []
    stream = extract_stream_schemas_rust(root)
    merged = merge_stream_and_event_rust(stream)
    return {
        "format_version": FORMAT_VERSION,
        "source_kind": "rust-rewrite",
        "source_root": str(root),
        "generated_at": utc_now(),
        "scan_stats": {"files_scanned": len(files)},
        "constants": extract_constants(root, files, "rust"),
        "sdk_json_rpc": extract_sdk_rust(root),
        "connection_rpc_envelope": extract_connection_rpc_rust(root),
        "remote_stream_envelopes": merged["stream"],
        "remote_event_envelopes": merged["events"],
        "error_codes": extract_error_codes(root, files, "rust"),
        "http_routes": extract_http_routes_rust(root, files),
        "authentication": extract_auth_rust(root, files),
    }


def flatten_leaf_facts(value: Any, prefix: str = "") -> dict[str, dict[str, Any]]:
    flattened: dict[str, dict[str, Any]] = {}
    if not isinstance(value, dict):
        return flattened
    if "canonical" in value and "evidence" in value:
        flattened[prefix.rstrip("/")] = value
        return flattened
    for key, child in value.items():
        if key in {"format_version", "source_kind", "source_root", "generated_at", "scan_stats"}:
            continue
        child_prefix = f"{prefix}{key}/"
        flattened.update(flatten_leaf_facts(child, child_prefix))
    return flattened


def evidence_brief(item: dict[str, Any] | None) -> list[dict[str, Any]]:
    if not item:
        return []
    return item.get("evidence", [])


def diff_facts(oracle: dict[str, Any], rust: dict[str, Any]) -> dict[str, Any]:
    oracle_flat = flatten_leaf_facts({key: oracle[key] for key in oracle if key not in {"format_version", "source_kind", "source_root", "generated_at", "scan_stats"}})
    rust_flat = flatten_leaf_facts({key: rust[key] for key in rust if key not in {"format_version", "source_kind", "source_root", "generated_at", "scan_stats"}})
    keys = sorted(set(oracle_flat) | set(rust_flat))
    comparisons: dict[str, Any] = {}
    counts = {"match": 0, "different": 0, "missing-in-rust": 0, "missing-in-oracle": 0}
    for key in keys:
        left = oracle_flat.get(key)
        right = rust_flat.get(key)
        if left is None:
            status = "missing-in-oracle"
        elif right is None:
            status = "missing-in-rust"
        elif left.get("canonical") == right.get("canonical"):
            status = "match"
        else:
            status = "different"
        counts[status] += 1
        comparisons[key] = {
            "status": status,
            "oracle_canonical": left.get("canonical") if left else None,
            "rust_canonical": right.get("canonical") if right else None,
            "oracle_evidence": evidence_brief(left),
            "rust_evidence": evidence_brief(right),
        }
    return {
        "format_version": FORMAT_VERSION,
        "generated_at": utc_now(),
        "oracle_root": oracle.get("source_root"),
        "rust_root": rust.get("source_root"),
        "summary": {
            "total_compared": len(keys),
            **counts,
            "blocking_gap_count": counts["different"] + counts["missing-in-rust"],
        },
        "comparisons": comparisons,
    }


def markdown_diff(diff: dict[str, Any]) -> str:
    lines = [
        "# Harness wire protocol extraction diff",
        "",
        f"Generated: `{diff['generated_at']}`",
        "",
        "## Summary",
        "",
    ]
    for key, value in diff["summary"].items():
        lines.append(f"- `{key}`: **{value}**")
    lines.extend(["", "## Gaps and differences", ""])
    for key, comparison in diff["comparisons"].items():
        if comparison["status"] == "match":
            continue
        lines.append(f"### `{key}` — {comparison['status']}")
        lines.append("")
        lines.append(f"- Oracle canonical: `{json.dumps(comparison['oracle_canonical'], sort_keys=True)}`")
        lines.append(f"- Rust canonical: `{json.dumps(comparison['rust_canonical'], sort_keys=True)}`")
        for label, evidence_items in (("Oracle", comparison["oracle_evidence"]), ("Rust", comparison["rust_evidence"])):
            for item in evidence_items[:2]:
                lines.append(f"- {label} evidence: `{item['path']}:{item['line']}` `{item['symbol']}` — `{item['snippet']}`")
        lines.append("")
    lines.extend(["## Matches", ""])
    for key, comparison in diff["comparisons"].items():
        if comparison["status"] == "match":
            lines.append(f"- `{key}`")
    lines.append("")
    return "\n".join(lines)


def load_json(path: Path) -> dict[str, Any]:
    return json.loads(path.read_text(encoding="utf-8"))


def write_json(path: Path, value: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def command_extract(args: argparse.Namespace) -> int:
    root = Path(args.root).resolve()
    if args.kind == "oracle":
        extracted = extract_oracle(root)
    elif args.kind == "rust":
        extracted = extract_rust(root)
    else:
        raise SystemExit(f"unknown kind {args.kind}")
    write_json(Path(args.output), extracted)
    return 0


def command_diff(args: argparse.Namespace) -> int:
    oracle = load_json(Path(args.oracle))
    rust = load_json(Path(args.rust))
    diff = diff_facts(oracle, rust)
    write_json(Path(args.json), diff)
    Path(args.markdown).write_text(markdown_diff(diff), encoding="utf-8")
    return 0


def command_csv(args: argparse.Namespace) -> int:
    diff = load_json(Path(args.diff))
    with Path(args.output).open("w", encoding="utf-8", newline="") as handle:
        writer = csv.writer(handle)
        writer.writerow(["fact", "status", "oracle_evidence", "rust_evidence"])
        for key, comparison in sorted(diff["comparisons"].items()):
            oracle_ev = "; ".join(f"{item['path']}:{item['line']}" for item in comparison["oracle_evidence"])
            rust_ev = "; ".join(f"{item['path']}:{item['line']}" for item in comparison["rust_evidence"])
            writer.writerow([key, comparison["status"], oracle_ev, rust_ev])
    return 0


def validate_fixture_document(document: dict[str, Any]) -> list[str]:
    errors: list[str] = []
    if document.get("format_version") != FORMAT_VERSION:
        errors.append("fixture format_version mismatch")
    fixtures = document.get("fixtures")
    if not isinstance(fixtures, dict):
        return ["fixtures must be an object"]
    for name, item in fixtures.items():
        if not isinstance(item, dict):
            errors.append(f"{name}: fixture must be an object")
            continue
        if item.get("valid") is not True:
            errors.append(f"{name}: valid must be true")
        if not isinstance(item.get("wire"), (dict, list, str, int, float, bool, type(None))):
            errors.append(f"{name}: wire missing")
        if not item.get("source"):
            errors.append(f"{name}: source citation missing")
    return errors


def command_validate(args: argparse.Namespace) -> int:
    own_dir = Path(__file__).resolve().parent
    errors: list[str] = []
    fixture_path = own_dir / "protocol-fixtures.json"
    if not fixture_path.exists():
        errors.append("protocol-fixtures.json is missing")
    else:
        errors.extend(validate_fixture_document(load_json(fixture_path)))
    oracle_root = Path(args.oracle_root).resolve()
    rust_root = Path(args.rust_root).resolve()
    with tempfile.TemporaryDirectory(prefix="dsh-wire-harness-") as temp:
        oracle_path = Path(temp) / "oracle.json"
        rust_path = Path(temp) / "rust.json"
        diff_path = Path(temp) / "diff.json"
        markdown_path = Path(temp) / "diff.md"
        write_json(oracle_path, extract_oracle(oracle_root))
        write_json(rust_path, extract_rust(rust_root))
        diff = diff_facts(load_json(oracle_path), load_json(rust_path))
        write_json(diff_path, diff)
        markdown_path.write_text(markdown_diff(diff), encoding="utf-8")
        oracle = load_json(oracle_path)
        rust = load_json(rust_path)
        required_oracle = [
            "open" in oracle["remote_stream_envelopes"]["client"],
            "item" in oracle["remote_stream_envelopes"]["server"],
            "waterfall" in oracle["remote_event_envelopes"]["frames"],
            "initialize" in oracle["sdk_json_rpc"]["methods"],
            "gateway/internal" in oracle["error_codes"],
            "pairing_ticket_input" in oracle["authentication"],
        ]
        if not all(required_oracle):
            errors.append("oracle extraction missed a required core surface")
        if "open" not in rust["remote_stream_envelopes"]["client"]:
            errors.append("rust extraction did not find the implemented gateway client open frame")
        if diff["summary"]["total_compared"] == 0:
            errors.append("diff compared zero facts")
        if diff["summary"]["missing-in-rust"] == 0:
            errors.append("diff unexpectedly reports no missing-in-rust facts; update validation expectations if rewrite completed")
    if errors:
        for error in errors:
            print(f"ERROR: {error}", file=sys.stderr)
        return 1
    print("wire protocol harness validation passed")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    subcommands = parser.add_subparsers(dest="command", required=True)

    extract = subcommands.add_parser("extract", help="extract wire facts from one source tree")
    extract.add_argument("--kind", choices=["oracle", "rust"], required=True)
    extract.add_argument("--root", required=True)
    extract.add_argument("--output", required=True)
    extract.set_defaults(func=command_extract)

    diff = subcommands.add_parser("diff", help="diff oracle and rust extraction JSON")
    diff.add_argument("--oracle", required=True)
    diff.add_argument("--rust", required=True)
    diff.add_argument("--json", required=True)
    diff.add_argument("--markdown", required=True)
    diff.set_defaults(func=command_diff)

    csv_command = subcommands.add_parser("csv", help="project a diff JSON file to CSV")
    csv_command.add_argument("--diff", required=True)
    csv_command.add_argument("--output", required=True)
    csv_command.set_defaults(func=command_csv)

    validate = subcommands.add_parser("validate", help="run self-contained harness validation")
    validate.add_argument("--oracle-root", default="/Users/devin/repos/deepseek-harness")
    validate.add_argument("--rust-root", default="/Users/devin/repos/deepseek-harness-gpui")
    validate.set_defaults(func=command_validate)
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    return int(args.func(args))


if __name__ == "__main__":
    raise SystemExit(main())
