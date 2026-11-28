#!/usr/bin/env python3
"""Standalone SQLite schema fixture validator and static TypeScript/Rust DDL differ.

Validation tooling only; it neither builds nor edits either checkout.  It uses
Python's stdlib sqlite3 module to materialize oracle-equivalent schema fixtures
in memory, verifies object inventories and enforcement behavior, extracts the
Session Segment DDL constants from the TypeScript oracle and Rust target, and
emits a machine-readable report.

Usage:
  python3 validate_sqlite_schemas.py \
    --oracle-root /Users/devin/repos/deepseek-harness \
    --target-root /Users/devin/repos/deepseek-harness-gpui \
    --output validation-report.json
"""

from __future__ import annotations

import argparse
import json
import re
import sqlite3
import sys
from pathlib import Path
from typing import Any

SCHEMA_VERSION = 1
APPLICATION_ID = 0x44535043
QUERY_SCHEMA_VERSION = 8
QUERY_APPLICATION_ID = 0x44534851
STORAGE_SCHEMA_VERSION = 1


def connect() -> sqlite3.Connection:
    con = sqlite3.connect(":memory:")
    con.execute("PRAGMA foreign_keys = ON")
    return con


def objects(con: sqlite3.Connection, schema: str = "main") -> dict[str, dict[str, Any]]:
    rows = con.execute(
        f"SELECT type, name, tbl_name, sql FROM {schema}.sqlite_master "
        "WHERE name NOT GLOB 'sqlite_autoindex*' ORDER BY type, name"
    ).fetchall()
    result: dict[str, dict[str, Any]] = {}
    for typ, name, tbl_name, sql in rows:
        key = f"{typ}:{name}"
        result[key] = {"type": typ, "name": name, "tbl_name": tbl_name, "sql": sql}
        if typ == "table":
            result[key]["columns"] = [
                {"cid": r[0], "name": r[1], "type": r[2], "notnull": bool(r[3]), "default": r[4], "pk": r[5]}
                for r in con.execute(f"PRAGMA {schema}.table_info({quote_ident(name)})")
            ]
            result[key]["foreign_keys"] = [
                {"id": r[0], "seq": r[1], "table": r[2], "from": r[3], "to": r[4],
                 "on_update": r[5], "on_delete": r[6], "match": r[7]}
                for r in con.execute(f"PRAGMA {schema}.foreign_key_list({quote_ident(name)})")
            ]
    return result


def quote_ident(value: str) -> str:
    return '"' + value.replace('"', '""') + '"'


def norm_sql(sql: str | None) -> str:
    return re.sub(r"\s+", " ", sql or "").strip()


def expect_error(con: sqlite3.Connection, sql: str, params: tuple[Any, ...] = ()) -> str:
    try:
        con.execute(sql, params)
    except sqlite3.Error as exc:
        return str(exc)
    raise AssertionError(f"expected SQLite error for {sql!r}")


def extract_ts_session_ddl(oracle_root: Path) -> str:
    path = oracle_root / "packages/session/session-persistence-sqlite/src/sqlite.ts"
    text = path.read_text()
    chunks: list[str] = []
    for marker in ("private createSchema", "private createAncestrySchema"):
        start = text.index(marker)
        pos = text.index("db.exec(`", start) + len("db.exec(`")
        end = text.index("`)", pos)
        chunks.append(text[pos:end])
    return "\n".join(chunks).replace("${APPLICATION_ID}", str(APPLICATION_ID)).replace("${SCHEMA_VERSION}", str(SCHEMA_VERSION))


def extract_rust_session_ddl(target_root: Path) -> tuple[str, dict[str, Any]]:
    path = target_root / "rust/crates/session/session-persistence-sqlite/src/schema.rs"
    text = path.read_text()
    chunks: list[str] = []
    missing: list[str] = []
    for name in ("CREATE_SCHEMA_SQL", "CREATE_ANCESTRY_SCHEMA_SQL"):
        match = re.search(r"pub const " + name + r": &str = r#\"\n(.*?)\n\"#;", text, re.S)
        if match:
            chunks.append(match.group(1))
        else:
            missing.append(name)
    crate_text = "\n".join(source.read_text() for source in sorted(path.parent.rglob("*.rs")))
    facts = {
        "path": str(path),
        "missing_constants": missing,
        "schema_file_contains_journal_mode_wal": "journal_mode" in text,
        "crate_contains_journal_mode_wal": "journal_mode" in crate_text,
        "counts_objects_for_nonempty_check": "type IN ('table', 'index', 'trigger', 'view')" in text,
        "uses_busy_timeout_pragma": "PRAGMA busy_timeout" in text,
        "uses_synchronous_full": "PRAGMA synchronous = FULL" in text,
        "rollback_failure_ignored_in_init": "let _ = conn.execute_batch(\"ROLLBACK\");" in text,
    }
    return "\n".join(chunks), facts


def execute_ddl(ddl: str) -> sqlite3.Connection:
    con = connect()
    con.executescript(ddl)
    return con


def validate_session_segment_fixture(ddl: str) -> dict[str, Any]:
    con = execute_ddl(ddl)
    inv = objects(con)
    checks: list[dict[str, Any]] = []

    def check(name: str, ok: bool, detail: Any = None) -> None:
        checks.append({"name": name, "ok": bool(ok), "detail": detail})

    expected_objects = {
        "table:segments", "table:traces", "index:exclusive_trace_head", "table:frames",
        "trigger:frames_no_update", "trigger:frames_no_delete", "trigger:segments_no_reparent",
        "table:segment_ancestors", "trigger:segments_index_ancestors",
        "trigger:ancestors_no_update", "trigger:ancestors_no_delete",
    }
    check("object_inventory_exact", set(inv) == expected_objects, sorted(set(inv) ^ expected_objects))
    check("application_id", con.execute("PRAGMA application_id").fetchone()[0] == APPLICATION_ID)
    check("user_version", con.execute("PRAGMA user_version").fetchone()[0] == SCHEMA_VERSION)
    check("strict_tables", all("STRICT" in (inv[f"table:{name}"]["sql"] or "") for name in ("segments", "traces", "frames", "segment_ancestors")))
    check("segment_ancestors_without_rowid", "WITHOUT ROWID" in inv["table:segment_ancestors"]["sql"])

    con.execute("INSERT INTO segments VALUES ('s0', NULL, NULL, 0)")
    con.execute("INSERT INTO segments VALUES ('s1', 's0', 5, 5)")
    con.execute("INSERT INTO segments VALUES ('s2', 's1', 10, 10)")
    ancestors = con.execute("SELECT ancestor_uuid, end_seq FROM segment_ancestors WHERE segment_uuid='s2' ORDER BY end_seq").fetchall()
    check("ancestor_trigger_transitive_rows", ancestors == [("s0", 5), ("s1", 10)], ancestors)

    con.execute("INSERT INTO frames VALUES ('s0', 0, 1, 0, X'7B7D')")
    check("frames_no_update", "append-only" in expect_error(con, "UPDATE frames SET end_seq=2"))
    check("frames_no_delete", "append-only" in expect_error(con, "DELETE FROM frames"))
    check("segments_no_reparent", "immutable" in expect_error(con, "UPDATE segments SET parent_end_seq=1 WHERE segment_uuid='s1'"))
    check("segment_self_parent_check", "CHECK" in expect_error(con, "INSERT INTO segments VALUES ('bad', 'bad', 0, 0)"))
    check("negative_base_seq_check", "CHECK" in expect_error(con, "INSERT INTO segments VALUES ('neg', NULL, NULL, -1)"))
    check("frame_range_check", "CHECK" in expect_error(con, "INSERT INTO frames VALUES ('s0', 2, 2, 0, X'00')"))
    check("frame_codec_check", "CHECK" in expect_error(con, "INSERT INTO frames VALUES ('s0', 2, 3, 2, X'00')"))
    check("segment_fk_enforced", "FOREIGN KEY" in expect_error(con, "INSERT INTO frames VALUES ('absent', 0, 1, 0, X'00')"))
    con.execute("INSERT INTO traces VALUES ('t1', '{}', 's0', 0)")
    check("exclusive_trace_head_unique", "UNIQUE" in expect_error(con, "INSERT INTO traces VALUES ('t2', '{}', 's0', 0)"))
    unique = con.execute("SELECT count(*) FROM sqlite_master WHERE type='index' AND name='exclusive_trace_head' AND sql LIKE '%UNIQUE%'").fetchone()[0]
    check("exclusive_trace_head_index", unique == 1)
    return {"database": "session-persistence-sqlite", "objects": inv, "checks": checks, "ok": all(c["ok"] for c in checks)}


def validate_storage_fixture() -> dict[str, Any]:
    con = connect()
    con.executescript(f"""
CREATE TABLE units (name TEXT PRIMARY KEY, version INTEGER NOT NULL) STRICT;
CREATE TABLE unit_globals (unit TEXT PRIMARY KEY REFERENCES units(name), value TEXT NOT NULL) STRICT;
CREATE TABLE "u_specimen_records" (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
PRAGMA user_version = {STORAGE_SCHEMA_VERSION};
""")
    inv = objects(con)
    checks: list[dict[str, Any]] = []
    def check(name: str, ok: bool, detail: Any = None) -> None:
        checks.append({"name": name, "ok": bool(ok), "detail": detail})
    check("object_inventory_exact", set(inv) == {"table:units", "table:unit_globals", "table:u_specimen_records"}, sorted(inv))
    check("strict_tables", all("STRICT" in inv[f"table:{n}"]["sql"] for n in ("units", "unit_globals", "u_specimen_records")))
    check("user_version", con.execute("PRAGMA user_version").fetchone()[0] == STORAGE_SCHEMA_VERSION)
    fks = inv["table:unit_globals"].get("foreign_keys", [])
    check("unit_globals_fk_no_action", fks == [{"id": 0, "seq": 0, "table": "units", "from": "unit", "to": "name", "on_update": "NO ACTION", "on_delete": "NO ACTION", "match": "NONE"}], fks)
    check("unit_globals_fk_enforced", "FOREIGN KEY" in expect_error(con, "INSERT INTO unit_globals VALUES ('absent', '{}')"))
    check("record_key_text_pk", any(c["name"] == "key" and c["type"] == "TEXT" and c["pk"] == 1 for c in inv["table:u_specimen_records"]["columns"]))
    return {"database": "storage-sqlite", "objects": inv, "checks": checks, "ok": all(c["ok"] for c in checks)}


def validate_query_fixture() -> dict[str, Any]:
    con = connect()
    con.executescript(f"""
PRAGMA application_id = {QUERY_APPLICATION_ID};
CREATE TABLE search_state (singleton INTEGER PRIMARY KEY CHECK (singleton = 1), global_generation INTEGER NOT NULL) STRICT;
INSERT OR IGNORE INTO search_state (singleton, global_generation) VALUES (1, 0);
CREATE TABLE persisted_sessions (
  id TEXT PRIMARY KEY, version INTEGER NOT NULL, created_at INTEGER NOT NULL,
  cwd TEXT, parent_session TEXT, seed_length INTEGER, delegation_depth INTEGER,
  agent_preset TEXT, revision TEXT NOT NULL, generation INTEGER NOT NULL
) STRICT;
CREATE VIRTUAL TABLE persisted_docs USING fts5(
  text, session_id UNINDEXED, seq UNINDEXED, type UNINDEXED, time UNINDEXED,
  surface UNINDEXED, codepoint_length UNINDEXED, tokenize = 'unicode61'
);
CREATE TEMP TABLE live_sessions (
  id TEXT PRIMARY KEY, version INTEGER NOT NULL, created_at INTEGER NOT NULL,
  cwd TEXT, parent_session TEXT, seed_length INTEGER, delegation_depth INTEGER,
  agent_preset TEXT, fingerprint TEXT NOT NULL, persisted INTEGER NOT NULL CHECK (persisted IN (0, 1)),
  generation INTEGER NOT NULL
) STRICT;
CREATE VIRTUAL TABLE temp.live_docs USING fts5(
  text, session_id UNINDEXED, seq UNINDEXED, type UNINDEXED, time UNINDEXED,
  surface UNINDEXED, codepoint_length UNINDEXED, tokenize = 'unicode61'
);
PRAGMA user_version = {QUERY_SCHEMA_VERSION};
""")
    main_inv = objects(con, "main")
    temp_inv = objects(con, "temp")
    checks: list[dict[str, Any]] = []
    def check(name: str, ok: bool, detail: Any = None) -> None:
        checks.append({"name": name, "ok": bool(ok), "detail": detail})
    expected_main = {
        "table:search_state", "table:persisted_sessions", "table:persisted_docs",
        "table:persisted_docs_data", "table:persisted_docs_idx", "table:persisted_docs_content",
        "table:persisted_docs_docsize", "table:persisted_docs_config",
    }
    check("persistent_object_inventory_exact", set(main_inv) == expected_main, sorted(set(main_inv) ^ expected_main))
    expected_temp = {
        "table:live_sessions", "table:live_docs", "table:live_docs_data", "table:live_docs_idx",
        "table:live_docs_content", "table:live_docs_docsize", "table:live_docs_config",
    }
    check("temporary_object_inventory_exact", set(temp_inv) == expected_temp, sorted(set(temp_inv) ^ expected_temp))
    check("application_id", con.execute("PRAGMA application_id").fetchone()[0] == QUERY_APPLICATION_ID)
    check("user_version", con.execute("PRAGMA user_version").fetchone()[0] == QUERY_SCHEMA_VERSION)
    check("search_state_singleton", "CHECK" in expect_error(con, "INSERT INTO search_state VALUES (2, 0)"))
    check("live_persisted_check", "CHECK" in expect_error(con, "INSERT INTO temp.live_sessions VALUES ('x',4,0,NULL,NULL,NULL,NULL,NULL,'f',2,0)"))
    con.execute("INSERT INTO persisted_docs VALUES ('needle text','s',0,'user/message',0,'conversation',11)")
    rows = con.execute("SELECT session_id, seq FROM persisted_docs WHERE persisted_docs MATCH 'needle'").fetchall()
    check("fts5_query_operational", rows == [("s", 0)], rows)
    return {"database": "session-query-sqlite", "main_objects": main_inv, "temp_objects": temp_inv, "checks": checks, "ok": all(c["ok"] for c in checks)}


def compare_session_ddl(oracle_root: Path, target_root: Path) -> dict[str, Any]:
    ts_ddl = extract_ts_session_ddl(oracle_root)
    rust_ddl, rust_facts = extract_rust_session_ddl(target_root)
    ts_con = execute_ddl(ts_ddl)
    rust_con = execute_ddl(rust_ddl)
    ts_inv = objects(ts_con)
    rust_inv = objects(rust_con)
    comparisons: list[dict[str, Any]] = []
    for key in sorted(set(ts_inv) | set(rust_inv)):
        left = ts_inv.get(key)
        right = rust_inv.get(key)
        comparisons.append({
            "object": key,
            "oracle_present": left is not None,
            "rust_present": right is not None,
            "literal_sql_match": left is not None and right is not None and left.get("sql") == right.get("sql"),
            "normalized_sql_match": left is not None and right is not None and norm_sql(left.get("sql")) == norm_sql(right.get("sql")),
            "columns_match": left is not None and right is not None and left.get("columns") == right.get("columns"),
            "foreign_keys_match": left is not None and right is not None and left.get("foreign_keys") == right.get("foreign_keys"),
        })
    return {
        "oracle_ddl_source": "packages/session/session-persistence-sqlite/src/sqlite.ts createSchema/createAncestrySchema",
        "rust_ddl_source": "rust/crates/session/session-persistence-sqlite/src/schema.rs constants",
        "object_comparisons": comparisons,
        "all_objects_present": all(c["oracle_present"] and c["rust_present"] for c in comparisons),
        "all_normalized_sql_match": all(c["normalized_sql_match"] for c in comparisons),
        "all_literal_sql_match": all(c["literal_sql_match"] for c in comparisons),
        "all_columns_match": all(c["columns_match"] for c in comparisons if c["oracle_present"] and c["rust_present"] and c["object"].startswith("table:")),
        "all_foreign_keys_match": all(c["foreign_keys_match"] for c in comparisons if c["oracle_present"] and c["rust_present"] and c["object"].startswith("table:")),
        "rust_static_facts": rust_facts,
    }


def placeholder_state(target_root: Path) -> dict[str, Any]:
    paths = {
        "storage_sqlite": target_root / "rust/crates/storage/storage-sqlite/src/units/u028c/mod.rs",
        "session_query_sqlite": target_root / "rust/crates/session-query/session-query-sqlite/src/units/u033b/mod.rs",
        "session_persistence_u027b": target_root / "rust/crates/session/session-persistence-sqlite/src/units/u027b/mod.rs",
        "session_persistence_u027c": target_root / "rust/crates/session/session-persistence-sqlite/src/units/u027c/mod.rs",
    }
    result: dict[str, Any] = {}
    for key, path in paths.items():
        text = path.read_text() if path.exists() else ""
        result[key] = {"path": str(path), "exists": path.exists(), "placeholder_only": "Replace this placeholder" in text, "line_count": len(text.splitlines())}
    return result


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--oracle-root", type=Path, default=Path("/Users/devin/repos/deepseek-harness"))
    parser.add_argument("--target-root", type=Path, default=Path("/Users/devin/repos/deepseek-harness-gpui"))
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()

    try:
        ts_ddl = extract_ts_session_ddl(args.oracle_root)
        report = {
            "tool": "validate_sqlite_schemas.py",
            "oracle_root": str(args.oracle_root),
            "target_root": str(args.target_root),
            "fixtures": {
                "session_segment": validate_session_segment_fixture(ts_ddl),
                "storage": validate_storage_fixture(),
                "session_query": validate_query_fixture(),
            },
            "session_segment_ts_vs_rust": compare_session_ddl(args.oracle_root, args.target_root),
            "rust_placeholder_state": placeholder_state(args.target_root),
        }
        report["ok"] = all(f["ok"] for f in report["fixtures"].values()) and report["session_segment_ts_vs_rust"]["all_normalized_sql_match"]
    except Exception as exc:  # report-generation failure is itself the validation result
        report = {"ok": False, "error": f"{type(exc).__name__}: {exc}"}

    text = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.output:
        args.output.write_text(text)
    else:
        sys.stdout.write(text)
    return 0 if report.get("ok") else 1


if __name__ == "__main__":
    raise SystemExit(main())
