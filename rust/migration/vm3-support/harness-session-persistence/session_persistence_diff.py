#!/usr/bin/env python3
"""Standalone TypeScript/Rust session-persistence diff harness.

This harness is intentionally static-plus-model based: it never builds either
repository and never mutates their checkouts. It extracts durable-format facts
from the TypeScript oracle and the Rust rewrite, compares them, and runs a
small Python reference model over a golden v4 JSONL fixture. Model results are
labelled as such; they are not a substitute for executing the real backends.
"""

from __future__ import annotations

import argparse
import json
import re
import sqlite3
import subprocess
import sys
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable

DEFAULT_TS_ROOT = Path("/Users/devin/repos/deepseek-harness")
DEFAULT_RUST_ROOT = Path("/Users/devin/repos/deepseek-harness-gpui")
SCRIPT_DIR = Path(__file__).resolve().parent
DEFAULT_FIXTURE = SCRIPT_DIR / "fixtures" / "session-v4-golden.json"

TS = {
    "core_types": "packages/core/session/src/types.ts",
    "core_validation": "packages/core/session/src/validation.ts",
    "core_index": "packages/core/session/src/index.ts",
    "known_events": "packages/core/session/src/known-event-types.ts",
    "seq_ranges": "packages/core/session/src/seq-ranges.ts",
    "format_filename": "packages/session/session-format/src/filename.ts",
    "format_chain": "packages/session/session-format/src/chain.ts",
    "catalog": "packages/session/session-format-catalog/src/generated.ts",
    "jsonl_format": "packages/session/session-persistence-jsonl/src/format.ts",
    "sqlite_schema": "packages/session/session-persistence-sqlite/src/sqlite.ts",
    "sqlite_codec": "packages/session/session-persistence-sqlite/src/codec.ts",
    "sqlite_frame": "packages/session/session-persistence-sqlite/src/frame.ts",
    "sqlite_migration": "packages/session/session-persistence-sqlite/src/migration.ts",
    "storage_contract": "packages/session/session-persistence/src/storage-contract.ts",
}

RS = {
    "core_events": "rust/crates/core/src/events.rs",
    "core_lib": "rust/crates/core/src/lib.rs",
    "core_header": "rust/crates/core/src/session_header.rs",
    "seq_ranges": "rust/crates/core/src/seq_ranges.rs",
    "format_filename": "rust/crates/session/session-format/src/filename.rs",
    "format_generation": "rust/crates/session/session-format/src/generation.rs",
    "jsonl_codec": "rust/crates/session/session-persistence-jsonl/src/codec.rs",
    "jsonl_paths": "rust/crates/session/session-persistence-jsonl/src/paths.rs",
    "sqlite_schema": "rust/crates/session/session-persistence-sqlite/src/schema.rs",
    "sqlite_codec": "rust/crates/session/session-persistence-sqlite/src/codec.rs",
    "sqlite_frame": "rust/crates/session/session-persistence-sqlite/src/frame.rs",
    "sqlite_lib": "rust/crates/session/session-persistence-sqlite/src/lib.rs",
    "storage_contract": "rust/crates/session/session-persistence/src/contract.rs",
}

MIGRATION_PACKAGES = [
    ("v0-to-v1", "packages/session/session-format-v0-to-v1/src/migration.ts", "rust/crates/session/session-format-v0-to-v1/src"),
    ("v1-to-v2", "packages/session/session-format-v1-to-v2/src/migration.ts", "rust/crates/session/session-format-v1-to-v2/src"),
    ("v2-to-v3", "packages/session/session-format-v2-to-v3/src/migration.ts", "rust/crates/session/session-format-v2-to-v3/src"),
    ("v3-to-v4", "packages/session/session-format-v3-to-v4/src/migration.ts", "rust/crates/session/session-format-v3-to-v4/src"),
]

SURFACE_EVENTS = {
    "system/message",
    "developer/message",
    "user/message",
    "assistant/message",
    "tool/result",
}


@dataclass(frozen=True)
class Source:
    root: Path
    relpath: str
    text: str

    def line(self, needle: str, start: int = 0) -> int | None:
        pos = self.text.find(needle, start)
        if pos < 0:
            return None
        return self.text.count("\n", 0, pos) + 1


def read_source(root: Path, relpath: str) -> Source:
    path = root / relpath
    return Source(root, relpath, path.read_text(encoding="utf-8"))


def ev(source: Source, needle: str, symbol: str) -> dict[str, Any]:
    line = source.line(needle)
    result: dict[str, Any] = {"path": source.relpath, "symbol": symbol}
    if line is not None:
        result["line"] = line
    return result


def compact_json(value: Any) -> str:
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def snake_to_camel(name: str) -> str:
    parts = name.split("_")
    return parts[0] + "".join(part[:1].upper() + part[1:] for part in parts[1:])


def extract_string_list(text: str, start_marker: str, end_marker: str) -> list[str]:
    start = text.index(start_marker)
    end = text.index(end_marker, start)
    return re.findall(r"'([^']+)'", text[start:end]) or re.findall(r'"([^"]+)"', text[start:end])


def extract_rust_string_array(text: str, const_name: str) -> list[str]:
    start = text.index(const_name)
    end = text.index("];", start)
    return re.findall(r'"([^"]+)"', text[start:end])


def extract_const_int(text: str, pattern: str) -> int | None:
    match = re.search(pattern, text, re.MULTILINE)
    if not match:
        return None
    return int(match.group(1), 0)


def extract_ts_interface_fields(text: str, interface_name: str) -> dict[str, bool]:
    start = text.index(f"interface {interface_name} {{")
    end = text.index("\n}", start)
    fields: dict[str, bool] = {}
    for line in text[start:end].splitlines()[1:]:
        match = re.match(r"\s{2}([A-Za-z_$][\w$]*)(\?)?:", line)
        if match:
            fields[match.group(1)] = bool(match.group(2))
    return fields


def extract_rust_struct_fields(text: str, struct_name: str) -> dict[str, bool]:
    start = text.index(f"pub struct {struct_name} {{")
    end = text.index("\n}", start)
    fields: dict[str, bool] = {}
    rename: str | None = None
    for line in text[start:end].splitlines()[1:]:
        rename_match = re.search(r'#\[serde\(rename = "([^"]+)"', line)
        if rename_match:
            rename = rename_match.group(1)
            continue
        field_match = re.match(r"\s*pub ([a-z][a-z0-9_]*)\s*:\s*([^,]+),", line)
        if field_match:
            rust_name, rust_type = field_match.groups()
            serialized = rename or snake_to_camel(rust_name)
            fields[serialized] = "Option<" in rust_type
            rename = None
    return fields


def split_top_level_entries(body: str) -> list[str]:
    entries: list[str] = []
    start = 0
    depth = 0
    quote: str | None = None
    escaped = False
    for index, char in enumerate(body):
        if quote is not None:
            if escaped:
                escaped = False
            elif char == "\\":
                escaped = True
            elif char == quote:
                quote = None
            continue
        if char in "'\"`":
            quote = char
        elif char in "([{":
            depth += 1
        elif char in ")]}":
            depth -= 1
        elif char == "," and depth == 0:
            entries.append(body[start:index])
            start = index + 1
    tail = body[start:]
    if tail.strip():
        entries.append(tail)
    return entries


def extract_zod_object_fields(text: str, const_name: str) -> dict[str, bool]:
    start = text.index(f"const {const_name} = z.object({{") + len(f"const {const_name} = z.object({{")
    end = text.index("\n}).strict()", start)
    fields: dict[str, bool] = {}
    for entry in split_top_level_entries(text[start:end]):
        match = re.match(r"\s*([A-Za-z_$][\w$]*)\s*:", entry)
        if match:
            fields[match.group(1)] = ".optional()" in entry
    return fields


def normalize_sql(sql: str) -> str:
    sql = re.sub(r"\s+", " ", sql.strip())
    sql = re.sub(r"\s*([(),;=<>!])\s*", r"\1", sql)
    sql = re.sub(r";$", "", sql)
    return sql.upper()


def consume_create_statement(text: str, start: int, kind: str) -> str:
    if kind == "TABLE":
        first_paren = text.index("(", start)
        depth = 0
        pos = first_paren
        while pos < len(text):
            char = text[pos]
            if char == "(":
                depth += 1
            elif char == ")":
                depth -= 1
                if depth == 0:
                    semi = text.index(";", pos)
                    return text[start : semi + 1]
            pos += 1
        raise ValueError("unterminated CREATE TABLE")
    if kind == "TRIGGER":
        end = text.index("END;", start) + len("END;")
        return text[start:end]
    semi = text.index(";", start)
    return text[start : semi + 1]


def extract_sql_objects(ddl: str) -> dict[str, dict[str, str]]:
    pattern = re.compile(r"CREATE\s+(UNIQUE\s+INDEX|TABLE|TRIGGER)\s+([A-Za-z_][\w]*)", re.IGNORECASE)
    objects: dict[str, dict[str, str]] = {}
    for match in pattern.finditer(ddl):
        raw_kind = re.sub(r"\s+", " ", match.group(1).upper())
        kind = "INDEX" if raw_kind == "UNIQUE INDEX" else raw_kind
        name = match.group(2)
        statement = consume_create_statement(ddl, match.start(), raw_kind.split()[-1])
        objects[f"{kind}:{name.lower()}"] = {
            "kind": kind,
            "name": name,
            "normalized": normalize_sql(statement),
        }
    return objects


def extract_ts_sqlite_ddl(text: str) -> str:
    chunks = re.findall(r"db\.exec\(`([^`]*)`\)", text, flags=re.DOTALL)
    ddl = "\n".join(chunk for chunk in chunks if "CREATE TABLE" in chunk or "CREATE TRIGGER" in chunk)
    # The TypeScript DDL template finishes createSchema with PRAGMA identity
    # assignments containing `${APPLICATION_ID}`/`${SCHEMA_VERSION}`. They are
    # identity metadata, not schema objects, and the Python probe extracts and
    # checks those constants separately.
    ddl = re.sub(r"PRAGMA\s+application_id\s*=\s*\$\{APPLICATION_ID\}\s*;", "", ddl, flags=re.IGNORECASE)
    ddl = re.sub(r"PRAGMA\s+user_version\s*=\s*\$\{SCHEMA_VERSION\}\s*;", "", ddl, flags=re.IGNORECASE)
    return ddl


def extract_rust_raw_const(text: str, const_name: str) -> str:
    pattern = rf'pub const {re.escape(const_name)}: &str = r#"(.*?)"#;'
    match = re.search(pattern, text, flags=re.DOTALL)
    if not match:
        raise ValueError(f"missing Rust raw constant {const_name}")
    return match.group(1)


def schema_probe(name: str, ddl: str) -> dict[str, Any]:
    result: dict[str, Any] = {"name": name, "executed": False}
    try:
        conn = sqlite3.connect(":memory:")
        conn.executescript(ddl)
        tables = {
            row[0]
            for row in conn.execute("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")
        }
        triggers = {row[0] for row in conn.execute("SELECT name FROM sqlite_master WHERE type='trigger'")}
        indexes = {row[0] for row in conn.execute("SELECT name FROM sqlite_master WHERE type='index' AND name NOT LIKE 'sqlite_%'")}
        conn.execute(
            "INSERT INTO segments (segment_uuid, parent_segment_uuid, parent_end_seq, base_seq) VALUES ('s0', NULL, NULL, 0)"
        )
        conn.execute(
            "INSERT INTO frames (segment_uuid, start_seq, end_seq, codec, payload) VALUES ('s0', 0, 1, 0, X'7B7D')"
        )
        update_failed = False
        delete_failed = False
        try:
            conn.execute("UPDATE frames SET end_seq = 2 WHERE segment_uuid = 's0'")
        except sqlite3.DatabaseError:
            update_failed = True
        try:
            conn.execute("DELETE FROM frames WHERE segment_uuid = 's0'")
        except sqlite3.DatabaseError:
            delete_failed = True
        conn.close()
        result.update(
            executed=True,
            tables=sorted(tables),
            triggers=sorted(triggers),
            indexes=sorted(indexes),
            frame_update_rejected=update_failed,
            frame_delete_rejected=delete_failed,
        )
    except Exception as exc:  # report the local sqlite runtime limitation separately
        result["error"] = f"{type(exc).__name__}: {exc}"
    return result


def encode_seq_ranges(values: list[int]) -> list[Any]:
    if any(index and value <= values[index - 1] for index, value in enumerate(values)):
        return list(values)
    encoded: list[Any] = []
    start = 0
    while start < len(values):
        end = start
        while end + 1 < len(values) and values[end + 1] == values[end] + 1:
            end += 1
        if end - start >= 2:
            encoded.append([values[start], values[end]])
        else:
            encoded.extend(values[start : end + 1])
        start = end + 1
    return encoded


def decode_seq_ranges(value: Any, max_entries: int) -> list[int]:
    if not isinstance(value, list):
        raise TypeError("sourceEventSeqs must be an array")
    decoded: list[int] = []
    has_range = False
    for entry in value:
        if isinstance(entry, int) and not isinstance(entry, bool):
            seq = entry
            if seq < 0 or seq > 2**53 - 1:
                raise TypeError("sourceEventSeqs must contain non-negative safe integers")
            if len(decoded) >= max_entries:
                raise TypeError("sourceEventSeqs exceeds its event sequence")
            decoded.append(seq)
            continue
        if not isinstance(entry, list) or len(entry) != 2:
            raise TypeError("sourceEventSeqs range entries must be [start, end] pairs")
        start, end = entry
        if not all(isinstance(x, int) and not isinstance(x, bool) and 0 <= x <= 2**53 - 1 for x in (start, end)):
            raise TypeError("sourceEventSeqs must contain non-negative safe integers")
        if end < start:
            raise TypeError("sourceEventSeqs ranges require start <= end")
        length = end - start + 1
        if length > max_entries - len(decoded):
            raise TypeError("sourceEventSeqs range exceeds its event sequence")
        decoded.extend(range(start, end + 1))
        has_range = True
    if has_range and any(index and x <= decoded[index - 1] for index, x in enumerate(decoded)):
        raise TypeError("sourceEventSeqs ranges must be strictly increasing")
    return decoded


def encode_jsonl_event_model(event: dict[str, Any], known_events: set[str]) -> dict[str, Any]:
    encoded = json.loads(json.dumps(event))
    sources = encoded.get("sourceEventSeqs")
    if encoded.get("type") in known_events and encoded.get("type") in SURFACE_EVENTS and isinstance(sources, list):
        if all(isinstance(x, int) and not isinstance(x, bool) and 0 <= x <= 2**53 - 1 for x in sources):
            encoded["sourceEventSeqs"] = encode_seq_ranges(sources)
    return encoded


def expand_jsonl_event_model(row: dict[str, Any], known_events: set[str]) -> dict[str, Any]:
    decoded = json.loads(json.dumps(row))
    sources = decoded.get("sourceEventSeqs")
    if decoded.get("type") in known_events and decoded.get("type") in SURFACE_EVENTS and isinstance(sources, list):
        decoded["sourceEventSeqs"] = decode_seq_ranges(sources, int(decoded.get("seq", 0)))
    return decoded


def scan_jsonl_model(raw: bytes, known_events: set[str], recovery: str = "recoverable") -> dict[str, Any]:
    header_end = raw.find(b"\n")
    if header_end < 0:
        raise ValueError("empty or header-less session log")
    header = json.loads(raw[:header_end].decode("utf-8"))
    committed = header_end + 1
    events: list[dict[str, Any]] = []
    issue: str | None = None
    pos = header_end + 1
    event_line = 0
    while pos < len(raw):
        newline = raw.find(b"\n", pos)
        if newline < 0:
            break  # torn tail: retained neither as an event nor as committed bytes
        line = raw[pos:newline]
        end_byte = newline + 1
        event_line += 1
        try:
            row = json.loads(line.decode("utf-8"))
        except Exception:
            message = f"corrupt session log: unparsable committed event at line {event_line}"
            if recovery == "strict":
                raise ValueError(message)
            issue = issue or message
            pos = end_byte
            continue
        kind = row.get("type") if isinstance(row, dict) else None
        if kind not in known_events and row.get("ignorable") is not True:
            raise ValueError(f"unknown required session event type: {kind}")
        if issue is not None:
            if kind == "turn/end":
                raise ValueError(issue)
            pos = end_byte
            continue
        try:
            event = expand_jsonl_event_model(row, known_events)
            expected = len(events)
            if event.get("seq") != expected:
                raise ValueError(f"session event seq {event.get('seq')} does not match log position {expected}")
            if event.get("ignorable") is False:
                raise ValueError("session event ignorable marker must be true when present")
        except Exception as exc:
            message = f"corrupt session log: invalid committed event at line {event_line}: {exc}"
            if recovery == "strict" or kind == "turn/end":
                raise ValueError(message)
            issue = message
            pos = end_byte
            continue
        events.append(event)
        committed = end_byte
        pos = end_byte
    inherited = 0
    for index, event in enumerate(events):
        if event.get("type") == "session/end-seed" and isinstance(event.get("data"), dict) and event["data"].get("inherited") is True:
            inherited = index
    return {
        "meta": header,
        "events": events,
        "committedBytes": committed,
        "inheritedEventCount": inherited,
    }


def json_value_equal(a: Any, b: Any) -> bool:
    return json.loads(compact_json(a)) == json.loads(compact_json(b))


def boolean_source_check(text: str, patterns: Iterable[str]) -> dict[str, bool]:
    return {pattern: bool(re.search(pattern, text, flags=re.DOTALL)) for pattern in patterns}


def compare_field_sets(ts_fields: dict[str, bool], rust_fields: dict[str, bool]) -> dict[str, Any]:
    return {
        "equal": ts_fields == rust_fields,
        "typescript": ts_fields,
        "rust": rust_fields,
        "missing_in_rust": sorted(set(ts_fields) - set(rust_fields)),
        "extra_in_rust": sorted(set(rust_fields) - set(ts_fields)),
        "optionality_differences": sorted(key for key in set(ts_fields) & set(rust_fields) if ts_fields[key] != rust_fields[key]),
    }


def migration_facts(ts_root: Path, rust_root: Path) -> list[dict[str, Any]]:
    facts: list[dict[str, Any]] = []
    for edge, ts_rel, rust_rel in MIGRATION_PACKAGES:
        ts_source = read_source(ts_root, ts_rel)
        name_match = re.search(r"name:\s*'([^']+)'", ts_source.text)
        from_match = re.search(r"fromVersion:\s*(\d+)", ts_source.text)
        to_match = re.search(r"toVersion:\s*(\d+)", ts_source.text)
        rust_dir = rust_root / rust_rel
        unit_files = sorted((rust_dir / "units").glob("u*/mod.rs"))
        placeholders = []
        for path in unit_files:
            text = path.read_text(encoding="utf-8")
            if "Replace this placeholder with the Rust implementation owned by this unit." in text:
                placeholders.append(str(path.relative_to(rust_root)))
        rust_lib = (rust_dir / "lib.rs").read_text(encoding="utf-8") if (rust_dir / "lib.rs").exists() else ""
        exported_symbols = sorted(set(re.findall(r"pub (?:fn|struct|enum|const)\s+([A-Za-z_][\w]*)", rust_lib)))
        facts.append(
            {
                "edge": edge,
                "typescript": {
                    "path": ts_rel,
                    "name": name_match.group(1) if name_match else None,
                    "fromVersion": int(from_match.group(1)) if from_match else None,
                    "toVersion": int(to_match.group(1)) if to_match else None,
                    "line": ts_source.line("defineSessionFormatMigration({"),
                },
                "rust": {
                    "path": rust_rel,
                    "unit_files": [str(path.relative_to(rust_root)) for path in unit_files],
                    "placeholder_units": placeholders,
                    "exported_migration_symbols": exported_symbols,
                    "implemented": bool(exported_symbols) and not placeholders,
                },
            }
        )
    return facts


def make_check(check_id: str, status: str, verified: bool, summary: str, **extra: Any) -> dict[str, Any]:
    return {"id": check_id, "status": status, "verified": verified, "summary": summary, **extra}


def git_revision(root: Path) -> str | None:
    try:
        completed = subprocess.run(
            ["git", "-C", str(root), "rev-parse", "HEAD"],
            check=False,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            timeout=5,
        )
    except Exception:
        return None
    revision = completed.stdout.strip()
    return revision if completed.returncode == 0 and re.fullmatch(r"[0-9a-f]{40}", revision) else None


def run(ts_root: Path, rust_root: Path, fixture_path: Path) -> dict[str, Any]:
    src_ts = {key: read_source(ts_root, rel) for key, rel in TS.items()}
    src_rs = {key: read_source(rust_root, rel) for key, rel in RS.items()}
    checks: list[dict[str, Any]] = []
    inferences: list[dict[str, Any]] = []

    # Constants.
    ts_format = extract_const_int(src_ts["core_types"].text, r"SESSION_FORMAT_VERSION\s*=\s*(\d+)")
    rs_format = extract_const_int(src_rs["core_events"].text, r"SESSION_FORMAT_VERSION:\s*u32\s*=\s*(\d+)")
    checks.append(
        make_check(
            "constants.session-format-version",
            "pass" if ts_format == rs_format == 4 else "fail",
            True,
            f"TypeScript SESSION_FORMAT_VERSION={ts_format}; Rust SESSION_FORMAT_VERSION={rs_format}",
            typescript={"value": ts_format, "evidence": ev(src_ts["core_types"], "SESSION_FORMAT_VERSION = 4", "SESSION_FORMAT_VERSION")},
            rust={"value": rs_format, "evidence": ev(src_rs["core_events"], "SESSION_FORMAT_VERSION: u32 = 4", "SESSION_FORMAT_VERSION")},
        )
    )

    ts_schema_version = extract_const_int(src_ts["sqlite_schema"].text, r"SCHEMA_VERSION\s*=\s*(\d+)")
    rs_schema_version = extract_const_int(src_rs["sqlite_schema"].text, r"SQLITE_SCHEMA_VERSION:\s*u32\s*=\s*(\d+)")
    ts_app = extract_const_int(src_ts["sqlite_schema"].text, r"APPLICATION_ID\s*=\s*(0x[0-9A-Fa-f]+|\d+)")
    rs_app = extract_const_int(src_rs["sqlite_schema"].text, r"SQLITE_APPLICATION_ID:\s*i32\s*=\s*(0x[0-9A-Fa-f]+|\d+)")
    checks.append(
        make_check(
            "constants.sqlite-schema-identity",
            "pass" if (ts_schema_version, ts_app) == (rs_schema_version, rs_app) == (1, 0x44535043) else "fail",
            True,
            f"schema user_version TS/Rust {ts_schema_version}/{rs_schema_version}, application_id TS/Rust {hex(ts_app or 0)}/{hex(rs_app or 0)}",
            typescript={"schemaVersion": ts_schema_version, "applicationId": ts_app, "evidence": ev(src_ts["sqlite_schema"], "SCHEMA_VERSION = 1", "SCHEMA_VERSION/APPLICATION_ID")},
            rust={"schemaVersion": rs_schema_version, "applicationId": rs_app, "evidence": ev(src_rs["sqlite_schema"], "SQLITE_SCHEMA_VERSION", "SQLITE_SCHEMA_VERSION/SQLITE_APPLICATION_ID")},
        )
    )

    ts_utf8 = extract_const_int(src_ts["sqlite_frame"].text, r"FRAME_CODEC_UTF8\s*=\s*(\d+)")
    ts_zstd = extract_const_int(src_ts["sqlite_frame"].text, r"FRAME_CODEC_ZSTD\s*=\s*(\d+)")
    ts_zlevel = extract_const_int(src_ts["sqlite_frame"].text, r"ZSTD_LEVEL\s*=\s*(\d+)")
    rs_utf8 = extract_const_int(src_rs["sqlite_frame"].text, r"FRAME_CODEC_UTF8:\s*i32\s*=\s*(\d+)")
    rs_zstd = extract_const_int(src_rs["sqlite_frame"].text, r"FRAME_CODEC_ZSTD:\s*i32\s*=\s*(\d+)")
    rs_zlevel = extract_const_int(src_rs["sqlite_frame"].text, r"FRAME_ZSTD_LEVEL:\s*i32\s*=\s*(\d+)")
    checks.append(
        make_check(
            "constants.sqlite-frame-codecs",
            "pass" if (ts_utf8, ts_zstd, ts_zlevel) == (rs_utf8, rs_zstd, rs_zlevel) == (0, 1, 3) else "fail",
            True,
            f"UTF8/Zstd/level TS={(ts_utf8, ts_zstd, ts_zlevel)} Rust={(rs_utf8, rs_zstd, rs_zlevel)}",
            typescript={"evidence": ev(src_ts["sqlite_frame"], "FRAME_CODEC_UTF8 = 0", "FRAME_CODEC_UTF8/FRAME_CODEC_ZSTD/ZSTD_LEVEL")},
            rust={"evidence": ev(src_rs["sqlite_frame"], "FRAME_CODEC_UTF8: i32 = 0", "FRAME_CODEC_UTF8/FRAME_CODEC_ZSTD/FRAME_ZSTD_LEVEL")},
        )
    )

    # Event vocabulary and surface vocabulary.
    ts_events = extract_string_list(src_ts["known_events"].text, "new Set([", "\n])")
    rs_events = extract_rust_string_array(src_rs["core_events"].text, "KNOWN_SESSION_EVENT_TYPES")
    checks.append(
        make_check(
            "vocabulary.known-event-types",
            "pass" if ts_events == rs_events else "fail",
            True,
            f"known event lists: {len(ts_events)} TS entries, {len(rs_events)} Rust entries; exact ordered equality={ts_events == rs_events}",
            differences={
                "missing_in_rust": sorted(set(ts_events) - set(rs_events)),
                "extra_in_rust": sorted(set(rs_events) - set(ts_events)),
                "order_equal": ts_events == rs_events,
                "rust_sorted": rs_events == sorted(rs_events),
            },
            typescript={"count": len(ts_events), "evidence": ev(src_ts["known_events"], "KNOWN_SESSION_EVENT_TYPES", "KNOWN_SESSION_EVENT_TYPES")},
            rust={"count": len(rs_events), "evidence": ev(src_rs["core_events"], "KNOWN_SESSION_EVENT_TYPES", "KNOWN_SESSION_EVENT_TYPES")},
        )
    )

    ts_surface_body = re.search(r"export type SurfaceEventType\s*=(.*?)\n\n", src_ts["core_types"].text, re.DOTALL)
    ts_surface = sorted(set(re.findall(r"'([^']+)'", ts_surface_body.group(1) if ts_surface_body else "")))
    rs_surface_fn = re.search(r"pub fn is_surface_event_type.*?matches!\((.*?)\n\s*\)\n\}", src_rs["core_events"].text, re.DOTALL)
    rs_surface = sorted(set(re.findall(r'"([^"]+)"', rs_surface_fn.group(1) if rs_surface_fn else "")))
    checks.append(
        make_check(
            "vocabulary.surface-event-types",
            "pass" if ts_surface == rs_surface == sorted(SURFACE_EVENTS) else "fail",
            True,
            f"surface event sets TS={ts_surface}; Rust={rs_surface}",
            typescript={"evidence": ev(src_ts["core_types"], "export type SurfaceEventType", "SurfaceEventType")},
            rust={"evidence": ev(src_rs["core_events"], "pub fn is_surface_event_type", "is_surface_event_type")},
        )
    )

    # Serialized shapes.
    ts_jsonl_header = extract_ts_interface_fields(src_ts["jsonl_format"].text, "HeaderLine")
    rs_jsonl_header = extract_rust_struct_fields(src_rs["jsonl_codec"].text, "JsonlHeaderLine")
    jsonl_header_cmp = compare_field_sets(ts_jsonl_header, rs_jsonl_header)
    checks.append(
        make_check(
            "schema.jsonl-header-fields",
            "pass" if jsonl_header_cmp["equal"] else "fail",
            True,
            "JSONL physical header field names and optionality " + ("match" if jsonl_header_cmp["equal"] else "differ"),
            comparison=jsonl_header_cmp,
            typescript={"evidence": ev(src_ts["jsonl_format"], "interface HeaderLine", "HeaderLine")},
            rust={"evidence": ev(src_rs["jsonl_codec"], "pub struct JsonlHeaderLine", "JsonlHeaderLine")},
        )
    )

    ts_sqlite_header = extract_zod_object_fields(src_ts["sqlite_codec"].text, "header")
    rs_sqlite_header = extract_rust_struct_fields(src_rs["core_header"].text, "SessionHeader")
    # Both SQLite codecs materialize an omitted delegationDepth as zero before
    # storage/after decode: TS zod uses `.default(0)` and Rust encode/decode
    # assign `Some(0)`. Compare effective stored cardinality, not merely the
    # input cardinality of the general logical Rust struct.
    delegation_depth_normalized = (
        ".default(0)" in src_ts["sqlite_codec"].text
        and "normalized.delegation_depth = Some(0)" in src_rs["sqlite_codec"].text
        and "header.delegation_depth = Some(0)" in src_rs["sqlite_codec"].text
    )
    if delegation_depth_normalized:
        ts_sqlite_header["delegationDepth"] = False
        rs_sqlite_header["delegationDepth"] = False
    sqlite_header_cmp = compare_field_sets(ts_sqlite_header, rs_sqlite_header)
    sqlite_header_cmp["delegationDepthZeroNormalization"] = delegation_depth_normalized
    checks.append(
        make_check(
            "schema.sqlite-logical-header-fields",
            "pass" if sqlite_header_cmp["equal"] else "fail",
            True,
            "SQLite logical header serialized fields " + ("match" if sqlite_header_cmp["equal"] else "differ"),
            comparison=sqlite_header_cmp,
            typescript={"evidence": ev(src_ts["sqlite_codec"], "const header = z.object", "header schema")},
            rust={"evidence": ev(src_rs["core_header"], "pub struct SessionHeader", "SessionHeader")},
        )
    )

    ts_event = extract_zod_object_fields(src_ts["sqlite_codec"].text, "event")
    rs_event = extract_rust_struct_fields(src_rs["core_events"].text, "EventEnvelope")
    event_cmp = compare_field_sets(ts_event, rs_event)
    checks.append(
        make_check(
            "schema.event-envelope-fields",
            "pass" if event_cmp["equal"] else "fail",
            True,
            "event envelope serialized fields " + ("match" if event_cmp["equal"] else "differ"),
            comparison=event_cmp,
            typescript={"evidence": ev(src_ts["sqlite_codec"], "const event = z.object", "event schema")},
            rust={"evidence": ev(src_rs["core_events"], "pub struct EventEnvelope", "EventEnvelope")},
        )
    )

    # Strictness of envelope decoding. This is a verified type-level difference with a containment caveat.
    rust_event_struct = src_rs["core_events"].text[src_rs["core_events"].text.index("pub struct EventEnvelope") :]
    rust_loose_decode = "pub ignorable: Option<bool>" in rust_event_struct and "pub surface_op: Option<Value>" in rust_event_struct
    ts_strict_decode = "ignorable: z.literal(true).optional()" in src_ts["sqlite_codec"].text and "surfaceOp: z.union" in src_ts["sqlite_codec"].text
    strictness_status = "gap" if rust_loose_decode and ts_strict_decode else "pass"
    checks.append(
        make_check(
            "schema.event-envelope-decode-strictness",
            strictness_status,
            True,
            "TypeScript SQLite decodeEvent strictly parses ignorable/surfaceOp/sourceEventSeqs; Rust serde EventEnvelope admits broader values at codec boundary, with stricter validate_at available only if callers invoke it",
            typescript={"strictCodec": ts_strict_decode, "evidence": ev(src_ts["sqlite_codec"], "const event = z.object", "decodeEvent")},
            rust={"broadCodec": rust_loose_decode, "validateAtEvidence": ev(src_rs["core_events"], "pub fn validate_at", "EventEnvelope::validate_at"), "decodeEvidence": ev(src_rs["sqlite_codec"], "pub fn decode_event_json", "decode_event_json")},
            caveat="No complete Rust SQLite backend call chain was found, so whether validate_at always contains this broader codec admission cannot be verified.",
        )
    )
    inferences.append(
        {
            "id": "inference.event-envelope-containment",
            "statement": "If a future Rust SQLite backend decodes frames without validate_stored_events/EventEnvelope::validate_at, it can accept records the TypeScript zod codec rejects.",
            "basis": ["schema.event-envelope-decode-strictness"],
            "confidence": "high",
        }
    )

    # SQLite DDL extraction, equivalence, and executable probe.
    ts_ddl = extract_ts_sqlite_ddl(src_ts["sqlite_schema"].text)
    rs_ddl = extract_rust_raw_const(src_rs["sqlite_schema"].text, "CREATE_SCHEMA_SQL") + "\n" + extract_rust_raw_const(src_rs["sqlite_schema"].text, "CREATE_ANCESTRY_SCHEMA_SQL")
    ts_objects = extract_sql_objects(ts_ddl)
    rs_objects = extract_sql_objects(rs_ddl)
    object_names_equal = set(ts_objects) == set(rs_objects)
    object_mismatches = sorted(key for key in set(ts_objects) & set(rs_objects) if ts_objects[key]["normalized"] != rs_objects[key]["normalized"])
    ddl_equal = object_names_equal and not object_mismatches
    ts_probe = schema_probe("typescript-ddl-model", ts_ddl)
    rs_probe = schema_probe("rust-ddl-model", rs_ddl)
    probe_ok = all(probe.get("executed") and probe.get("frame_update_rejected") and probe.get("frame_delete_rejected") for probe in (ts_probe, rs_probe))
    checks.append(
        make_check(
            "schema.sqlite-ddl",
            "pass" if ddl_equal else "fail",
            True,
            f"SQLite objects extracted: TS={len(ts_objects)} Rust={len(rs_objects)}; normalized DDL equality={ddl_equal}",
            objectNamesEqual=object_names_equal,
            mismatchedObjects=object_mismatches,
            missingInRust=sorted(set(ts_objects) - set(rs_objects)),
            extraInRust=sorted(set(rs_objects) - set(ts_objects)),
            typescript={"evidence": ev(src_ts["sqlite_schema"], "private createSchema", "SqliteStore.createSchema/createAncestrySchema")},
            rust={"evidence": ev(src_rs["sqlite_schema"], "CREATE_SCHEMA_SQL", "CREATE_SCHEMA_SQL/CREATE_ANCESTRY_SCHEMA_SQL")},
        )
    )
    checks.append(
        make_check(
            "probe.sqlite-ddl-execution",
            "pass" if probe_ok else "gap",
            True,
            "stdlib sqlite3 execution of extracted DDL and append-only trigger probe",
            typescriptProbe=ts_probe,
            rustProbe=rs_probe,
            caveat="This validates the extracted DDL text in Python's SQLite, not either implementation's runtime connection setup.",
        )
    )

    # JSONL/scanner semantics feature comparison.
    ts_scanner_features = boolean_source_check(
        src_ts["jsonl_format"].text,
        [
            r"ignoring a final record without a newline as a torn tail",
            r"this\.committedBytes\s*=\s*endByte",
            r"type === 'turn/end'\) throw this\.issue",
            r"if \(this\.recovery === 'strict'\) throw issue",
            r"assertV4RowAdmission\(decoded, KNOWN_SESSION_EVENT_TYPES\)",
        ],
    )
    rs_scanner_features = boolean_source_check(
        src_rs["jsonl_codec"].text,
        [
            r"ignoring any incomplete trailing record without",
            r"self\.committed_bytes\s*=\s*end_byte",
            r"if is_turn_end\s*\{\s*return Err\(SessionPersistenceError::corruption\(prev_issue\.clone\(\)\)\)",
            r"self\.recovery == SessionFormatRecovery::Strict",
            r"validate_v4_row_admission\(&raw_value\)",
        ],
    )
    scanner_features_equal = all(ts_scanner_features.values()) and all(rs_scanner_features.values())
    checks.append(
        make_check(
            "behavior.jsonl-scanner-static-features",
            "pass" if scanner_features_equal else "gap",
            True,
            "static scanner features: torn-tail retention, committed-byte advancement, recoverable-tail suppression/turn-end failure, strict mode, V4 admission ordering",
            typescriptFeatures=ts_scanner_features,
            rustFeatures=rs_scanner_features,
            typescript={"evidence": ev(src_ts["jsonl_format"], "export class SessionLogScanner", "SessionLogScanner")},
            rust={"evidence": ev(src_rs["jsonl_codec"], "pub struct SessionLogScanner", "SessionLogScanner")},
        )
    )

    # Sequence-range, filename, and path reference probes.
    seq_values = [0, 1, 2, 5, 6, 9, 10, 11, 12]
    seq_encoded = encode_seq_ranges(seq_values)
    seq_roundtrip = decode_seq_ranges(seq_encoded, 20)
    seq_probe_ok = seq_encoded == [[0, 2], 5, 6, [9, 12]] and seq_roundtrip == seq_values
    seq_static_ok = "end - start >= 2" in src_ts["seq_ranges"].text and "end - start >= 2" in src_rs["seq_ranges"].text
    checks.append(
        make_check(
            "probe.source-event-seqs-ranges",
            "pass" if seq_probe_ok and seq_static_ok else "fail",
            True,
            f"range model encoded {seq_values} as {seq_encoded} and expanded it losslessly; both sources use length>=3 profitable runs",
            model={"input": seq_values, "encoded": seq_encoded, "roundtrip": seq_roundtrip},
            typescript={"evidence": ev(src_ts["seq_ranges"], "encodeSeqRanges", "encodeSeqRanges/decodeSeqRanges")},
            rust={"evidence": ev(src_rs["seq_ranges"], "encode_seq_ranges", "encode_seq_ranges/decode_seq_ranges")},
        )
    )

    filenames = {0: "session.jsonl", 1: "session.v1.jsonl", 4: "session.v4.jsonl"}
    bad_names = ["session.v0.jsonl", "session.v01.jsonl", "session.V1.jsonl", "session.v4.jsonl.tmp"]
    filename_static_ok = all(term in src_ts["format_filename"].text for term in ["session.jsonl", "session.v${generation}.jsonl", "CANONICAL_LOG_FILENAME"]) and all(
        term in src_rs["format_filename"].text for term in ["session.jsonl", "session.v{version}.jsonl", "bytes[0] == b'0'"]
    )
    checks.append(
        make_check(
            "probe.generation-filename-rules",
            "pass" if filename_static_ok else "fail",
            True,
            "canonical generation filenames and rejection of v0/leading-zero/noncanonical names are present in both implementations",
            expected=filenames,
            rejected=bad_names,
            typescript={"evidence": ev(src_ts["format_filename"], "sessionFormatLogFilename", "sessionFormatLogFilename/parseSessionFormatLogFilename")},
            rust={"evidence": ev(src_rs["format_filename"], "session_format_log_filename", "session_format_log_filename/parse_session_format_log_filename")},
        )
    )

    path_cases = {
        "encodeSegment('.')": "~002E",
        "encodeSegment('..')": "~002E~002E",
        "encodeSegment('a/b~c')": "a~002Fb~007Ec",
        "projectKey('/')": "--root--",
    }
    path_static_ok = all(term in src_ts["jsonl_format"].text for term in ["~002E", "padStart(4, '0')", "`--${slug.slice(0, 251)}--`"]) and all(
        term in src_rs["jsonl_paths"].text for term in ["~002E", "~{code:04X}", "min(251)"]
    )
    checks.append(
        make_check(
            "probe.path-encoding-rules",
            "pass" if path_static_ok else "fail",
            True,
            "UTF-16 code-unit escaping, traversal sentinels, project-key delimiters, and 251-code-unit bound are statically present in both implementations",
            cases=path_cases,
            typescript={"evidence": ev(src_ts["jsonl_format"], "export function encodeSegment", "encodeSegment/projectKey/sessionDir")},
            rust={"evidence": ev(src_rs["jsonl_paths"], "pub fn encode_segment", "encode_segment/project_key/session_dir")},
        )
    )

    # Golden JSONL round-trip reference model.
    fixture = json.loads(fixture_path.read_text(encoding="utf-8"))
    header = fixture["header"]
    logical_events = fixture["events"]
    known_set = set(ts_events)
    physical_rows = [encode_jsonl_event_model(event, known_set) for event in logical_events]
    jsonl = compact_json(header) + "\n" + "\n".join(compact_json(row) for row in physical_rows) + "\n"
    scanned = scan_jsonl_model(jsonl.encode("utf-8"), known_set)
    roundtrip_equal = all(json_value_equal(a, b) for a, b in zip(logical_events, scanned["events"])) and len(scanned["events"]) == len(logical_events)
    torn = scan_jsonl_model((jsonl + '{"type":"turn/end"').encode("utf-8"), known_set)
    torn_ok = torn["committedBytes"] == len(jsonl.encode("utf-8")) and len(torn["events"]) == len(logical_events)
    corrupt_raw = jsonl.encode("utf-8") + b"not-json\n" + compact_json({"type":"turn/start","seq":len(logical_events),"time":999,"data":{"turn":2}}).encode("utf-8") + b"\n"
    corrupt = scan_jsonl_model(corrupt_raw, known_set)
    corrupt_suppressed = len(corrupt["events"]) == len(logical_events)
    jsonl_sqlite_difference = any(row.get("sourceEventSeqs") != event.get("sourceEventSeqs") for row, event in zip(physical_rows, logical_events))
    checks.append(
        make_check(
            "probe.jsonl-roundtrip-reference-model",
            "pass" if roundtrip_equal and torn_ok and corrupt_suppressed and jsonl_sqlite_difference else "fail",
            False,
            "Python reference model round-tripped the golden v4 JSONL fixture, ignored a torn tail, suppressed events after a recoverable corrupt row, and range-encoded only JSONL sourceEventSeqs",
            model={
                "fixture": str(fixture_path),
                "eventCount": len(logical_events),
                "roundtripEqual": roundtrip_equal,
                "committedBytes": scanned["committedBytes"],
                "tornTailCommittedBytes": torn["committedBytes"],
                "postCorruptionSuppressed": corrupt_suppressed,
                "jsonlRangeEncodingObserved": jsonl_sqlite_difference,
            },
            caveat="Model behavior is derived from cited TypeScript/Rust scanner and range code; it does not execute either implementation.",
        )
    )

    # Event ordering and fail-closed validation.
    ordering_static = all(term in src_ts["storage_contract"].text for term in ["assertContiguous", "cursor + index", "KNOWN_SESSION_EVENT_TYPES.has", "adoptSessionEvent"]) and all(
        term in src_rs["storage_contract"].text for term in ["assert_contiguous", "checked_add(index as u64)", "is_known_session_event_type", "validate_event_sequence"]
    )
    ordering_examples = {
        "accept": {"cursor": 3, "seqs": [3], "expected": "accept"},
        "reject": {"cursor": 2, "seqs": [3], "expected": "reject expected=2 actual=3"},
    }
    checks.append(
        make_check(
            "behavior.event-ordering-and-unknown-vocabulary",
            "pass" if ordering_static else "fail",
            True,
            "both storage contracts enforce contiguous cursor+index append order and fail closed on unknown non-ignorable event types",
            examples=ordering_examples,
            typescript={"evidence": ev(src_ts["storage_contract"], "export function assertContiguous", "assertContiguous/validateStoredEvents")},
            rust={"evidence": ev(src_rs["storage_contract"], "pub fn assert_contiguous", "assert_contiguous/validate_stored_events")},
        )
    )

    payload_validation_gap = "assertMessageEventShape" in src_ts["core_index"].text and "validate_event_sequence" in src_rs["storage_contract"].text and "SurfaceManager" not in src_rs["core_events"].text
    checks.append(
        make_check(
            "behavior.payload-and-surface-validation-depth",
            "gap" if payload_validation_gap else "pass",
            True,
            "TypeScript validateStoredEvents reaches adoptSessionEvent message/surface payload validation; Rust validate_stored_events reaches envelope-level validate_event_sequence only, and no Rust SurfaceManager equivalent was found in inspected core/persistence sources",
            typescript={"adoptEvidence": ev(src_ts["core_index"], "export function adoptSessionEvent", "adoptSessionEvent"), "validateEvidence": ev(src_ts["core_validation"], "assertSessionEventEnvelope", "assertSessionEventEnvelope/assertCurrentLlmShape")},
            rust={"validateEvidence": ev(src_rs["core_events"], "pub fn validate_event_sequence", "validate_event_sequence/EventEnvelope::validate_at"), "contractEvidence": ev(src_rs["storage_contract"], "validate_event_sequence(events", "validate_stored_events")},
            caveat="This is a negative search over the inspected Rust core/session-persistence files, not proof that no surface validator exists elsewhere in the workspace.",
        )
    )

    # Migration inventory.
    migrations = migration_facts(ts_root, rust_root)
    migration_missing = [fact["edge"] for fact in migrations if not fact["rust"]["implemented"]]
    checks.append(
        make_check(
            "migration.adjacent-edge-inventory",
            "gap" if migration_missing else "pass",
            True,
            "TypeScript has the complete v0→v1→v2→v3→v4 adjacent migration inventory; inspected Rust migration crates are placeholder-only at their owned unit files",
            edges=migrations,
            missingRustEdges=migration_missing,
            typescriptCatalogEvidence=ev(src_ts["catalog"], "migrations: [", "sessionFormatCatalogOptions.migrations"),
            rustCatalogEvidence={"path": "rust/crates/session/session-format-catalog/src/units/u030c/mod.rs", "symbol": "u030c", "line": 3},
        )
    )

    chain_static = all(term in src_ts["format_chain"].text for term in ["must declare adjacent", "is missing", "does not lead to current", "is duplicated"]) and all(
        term in src_rs["format_generation"].text for term in ["NonAdjacentMigration", "MissingMigration", "OrphanMigration", "DuplicateMigration"]
    )
    checks.append(
        make_check(
            "migration.chain-planner-semantics",
            "pass" if chain_static else "gap",
            True,
            "both chain planners statically reject non-adjacent, duplicate, missing, and orphan migration edges; Rust has the generic planner even though concrete edge implementations are absent",
            typescript={"evidence": ev(src_ts["format_chain"], "createSessionFormatChain", "createSessionFormatChain")},
            rust={"evidence": ev(src_rs["format_generation"], "pub struct SessionFormatChain", "SessionFormatChain")},
        )
    )

    # Ownership-unit backend completeness probes.
    unit_paths = {
        "jsonl": [rust_root / "rust/crates/session/session-persistence-jsonl/src/units" / unit / "mod.rs" for unit in ("u020a", "u020b", "u020c")],
        "sqlite": [rust_root / "rust/crates/session/session-persistence-sqlite/src/units" / unit / "mod.rs" for unit in ("u027b", "u027c")],
    }
    unit_status: dict[str, list[dict[str, Any]]] = {}
    for backend, paths in unit_paths.items():
        rows = []
        for path in paths:
            text = path.read_text(encoding="utf-8") if path.exists() else ""
            rows.append(
                {
                    "path": str(path.relative_to(rust_root)),
                    "exists": path.exists(),
                    "placeholder": "Replace this placeholder with the Rust implementation owned by this unit." in text,
                    "lines": len(text.splitlines()) if text else 0,
                }
            )
        unit_status[backend] = rows
    backend_gap = any(row["placeholder"] or not row["exists"] for rows in unit_status.values() for row in rows)
    checks.append(
        make_check(
            "implementation.backend-completeness",
            "gap" if backend_gap else "pass",
            True,
            "Rust JSONL/SQLite support modules exist, but the owned backend implementation unit files are placeholders; live open/create/append/import/lease behavior cannot be diffed as implemented Rust behavior",
            units=unit_status,
            typescriptSqliteEvidence=ev(src_ts["sqlite_schema"], "export class SqliteStore", "SqliteStore"),
            typescriptMigrationEvidence=ev(src_ts["sqlite_migration"], "export class LegacySessionMigration", "LegacySessionMigration"),
        )
    )

    # Round-trip compression behavior, static.
    frame_static = all(term in src_ts["sqlite_frame"].text for term in ["frame.length < utf8.length", "lines.join('\\n')", ".split('\\n')"]) and all(
        term in src_rs["sqlite_frame"].text for term in ["compressed.len() < utf8.len()", "lines.join(\"\\n\")", "text.split('\\n')"]
    )
    zstd_injection_difference = "zstdCompressSync" in src_ts["sqlite_frame"].text and "Option<&dyn ZstdFrameCodec>" in src_rs["sqlite_frame"].text
    checks.append(
        make_check(
            "behavior.sqlite-frame-roundtrip-static",
            "pass" if frame_static else "fail",
            True,
            "both frame implementations join single-line JSON with LF, use zstd only when strictly smaller, and split LF on decode; Rust injects an optional ZstdFrameCodec whereas TypeScript uses node:zlib directly",
            typescript={"evidence": ev(src_ts["sqlite_frame"], "export function encodeFrame", "encodeFrame/decodeFrame")},
            rust={"evidence": ev(src_rs["sqlite_frame"], "pub fn encode_frame", "encode_frame/decode_frame"), "zstdOptionalInjection": zstd_injection_difference},
        )
    )
    if zstd_injection_difference:
        inferences.append(
            {
                "id": "inference.zstd-availability",
                "statement": "Rust frame behavior depends on the caller supplying a ZstdFrameCodec; if production wiring passes None under compression='zstd', zstd compression silently degrades to UTF-8 for writes and zstd reads fail closed.",
                "basis": ["behavior.sqlite-frame-roundtrip-static"],
                "confidence": "medium",
            }
        )

    # Summary and critical findings.
    counts = {"pass": 0, "fail": 0, "gap": 0}
    for check in checks:
        counts[check["status"]] = counts.get(check["status"], 0) + 1
    critical: list[str] = []
    if migration_missing:
        critical.append(
            "Rust concrete session-format migrations/catalog are not implemented in the inspected checkout: "
            + ", ".join(migration_missing)
            + " unit files are placeholders, so real historical-format migration round-trips cannot be validated."
        )
    if backend_gap:
        critical.append(
            "Rust JSONL/SQLite backend implementation units u020a-u020c and u027b-u027c are placeholders; schema/codec/scanner support exists, but end-to-end create/open/append/import/lease behavior is absent from the inspected rewrite."
        )
    if strictness_status == "gap":
        critical.append(
            "Rust EventEnvelope deserialization is broader than the TypeScript SQLite zod codec at the codec boundary (notably ignorable:false and arbitrary surfaceOp/sourceEventSeqs shapes); containment depends on callers invoking validate_at/validate_stored_events."
        )
    if payload_validation_gap:
        critical.append(
            "No Rust equivalent of TypeScript adoptSessionEvent/validateSessionEventData/SurfaceManager payload-and-surface validation was found in inspected core/session-persistence sources."
        )

    return {
        "generatedAt": datetime.now(timezone.utc).isoformat(),
        "harness": {
            "name": "harness-session-persistence",
            "mode": "static extraction + sqlite DDL execution + independent Python reference probes",
            "script": str(Path(__file__).resolve()),
            "doesNotBuildOrMutateInputs": True,
        },
        "inputs": {
            "typescriptRoot": str(ts_root),
            "typescriptRevision": git_revision(ts_root),
            "rustRoot": str(rust_root),
            "rustRevision": git_revision(rust_root),
            "fixture": str(fixture_path),
        },
        "summary": {"checks": len(checks), **counts, "criticalFindings": len(critical)},
        "checks": checks,
        "inferences": inferences,
        "criticalFindings": critical,
        "verifiedVsInferencePolicy": "checks with verified=true are direct source facts or direct executions of extracted DDL; probe.jsonl-roundtrip-reference-model has verified=false because it is an independent model. inferences are explicitly separated.",
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ts-root", type=Path, default=DEFAULT_TS_ROOT)
    parser.add_argument("--rust-root", type=Path, default=DEFAULT_RUST_ROOT)
    parser.add_argument("--fixture", type=Path, default=DEFAULT_FIXTURE)
    parser.add_argument("--out", type=Path, default=SCRIPT_DIR / "session-persistence-diff-report.json")
    parser.add_argument("--pretty", action="store_true", default=True)
    args = parser.parse_args(argv)

    report = run(args.ts_root, args.rust_root, args.fixture)
    args.out.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(json.dumps({"out": str(args.out), "summary": report["summary"], "criticalFindings": report["criticalFindings"]}, indent=2))
    return 1 if report["summary"].get("fail", 0) else 0


if __name__ == "__main__":
    sys.exit(main())
