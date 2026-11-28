#!/usr/bin/env python3
"""Internal consistency checks for the session-format migration matrix artifacts."""

from __future__ import annotations

import csv
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
MATRIX = ROOT / "session-format-migration-matrix.json"
EVENTS_CSV = ROOT / "event-presence-matrix.csv"
EDGES_CSV = ROOT / "migration-edges.csv"


def fail(message: str) -> None:
    raise AssertionError(message)


def main() -> int:
    data = json.loads(MATRIX.read_text())
    if data["schema_version"] != 1:
        fail("schema_version must be 1")
    if data["current_writer"]["version"] != 4:
        fail("current writer must be v4 in this oracle matrix")

    versions = data["versions"]
    if [row["version"] for row in versions] != [0, 1, 2, 3, 4]:
        fail("versions must be exactly 0..4 in order")
    expected_schema_counts = {
        0: (54, 415),
        1: (54, 415),
        2: (56, 435),
        3: (60, 467),
        4: (68, 655),
    }
    for row in versions:
        events = row["event_inventory"]["events"]
        if events != sorted(events):
            fail(f"v{row['version']} events are not sorted")
        if len(events) != len(set(events)) or len(events) != row["event_inventory"]["count"]:
            fail(f"v{row['version']} event count mismatch")
        roots, types = expected_schema_counts[row["version"]]
        if (row["event_inventory"]["schema_root_count"], row["event_inventory"]["schema_type_count"]) != (roots, types):
            fail(f"v{row['version']} schema root/type count mismatch")
        if row["canonical_uncompressed_basename"] != ("session.jsonl" if row["version"] == 0 else f"session.v{row['version']}.jsonl"):
            fail(f"v{row['version']} canonical basename mismatch")

    edges = data["migration_edges"]
    if [(edge["from"], edge["to"]) for edge in edges] != [(0, 1), (1, 2), (2, 3), (3, 4)]:
        fail("migration edges must be the unique adjacent chain 0->1->2->3->4")
    if data["migration_ordering_and_composition"]["ordering"] != ["0->1", "1->2", "2->3", "3->4"]:
        fail("ordering does not match edges")
    for edge in edges:
        for key in ("transformation_order", "explicit_refusals", "reference_remapping", "inherited_cut", "extension_policy", "citations"):
            if key not in edge:
                fail(f"edge {edge['from']}->{edge['to']} lacks {key}")
        if not edge["citations"]:
            fail(f"edge {edge['from']}->{edge['to']} lacks citations")
    if edges[-1]["child_evidence_prerequisite"]["required_for_historical_body"] is not True:
        fail("V3->V4 must record the child-evidence prerequisite")

    direction = data["reader_directionality_matrix"]
    by_version = {row["stored_version"]: row for row in direction if isinstance(row["stored_version"], int)}
    for version in range(5):
        expected = [f"{n}->{n + 1}" for n in range(version, 4)]
        if by_version[version]["migration_chain"] != expected:
            fail(f"directionality chain for v{version} is wrong")
    if by_version[4]["migration_chain"] or by_version[4]["reader_action"] != "current":
        fail("current v4 must bypass migration")
    if not any(row["stored_version"] == ">=5" and "unsupported" in row["reader_action"] for row in direction):
        fail("future-version unsupported row is missing")

    presence_rows = list(csv.DictReader(EVENTS_CSV.open()))
    if not presence_rows:
        fail("event presence CSV is empty")
    inventory = {
        version: set(row["event_inventory"]["events"])
        for version, row in enumerate(versions)
    }
    csv_events = set()
    for row in presence_rows:
        event = row["event"]
        csv_events.add(event)
        for version in range(5):
            expected = "1" if event in inventory[version] else "0"
            if row[f"v{version}"] != expected:
                fail(f"presence mismatch for {event} v{version}")
    union = set().union(*inventory.values())
    if csv_events != union:
        fail("event presence CSV union does not match JSON inventories")

    edge_rows = list(csv.DictReader(EDGES_CSV.open()))
    if [row["edge"] for row in edge_rows] != ["0->1", "1->2", "2->3", "3->4"]:
        fail("migration edge CSV ordering mismatch")

    # Citation hygiene: every citation has an absolute oracle path, a line range,
    # and a note. This does not re-verify oracle content; it prevents incomplete rows.
    def walk(value: object) -> None:
        if isinstance(value, dict):
            if {"path", "lines", "note"} <= set(value):
                path = str(value["path"])
                if not path.startswith("/Users/devin/repos/deepseek-harness/"):
                    fail(f"citation path is not exact oracle path: {path}")
                if not value["lines"] or not value["note"]:
                    fail(f"incomplete citation: {value}")
                oracle_file = Path(path)
                if not oracle_file.is_file():
                    fail(f"citation path does not exist: {path}")
                line_range = str(value["lines"]).split("-")
                if not line_range[0].isdigit() or not line_range[-1].isdigit():
                    fail(f"citation line range is not numeric: {value['lines']}")
                if int(line_range[-1]) > len(oracle_file.read_text().splitlines()):
                    fail(f"citation exceeds file length: {path}:{value['lines']}")
            for child in value.values():
                walk(child)
        elif isinstance(value, list):
            for child in value:
                walk(child)

    walk(data)
    print("matrix validation passed")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except AssertionError as error:
        print(f"matrix validation failed: {error}", file=sys.stderr)
        raise SystemExit(1)
