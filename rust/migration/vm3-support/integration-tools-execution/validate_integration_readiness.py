#!/usr/bin/env python3
"""Validate structural invariants of integration-readiness.json and scope-inventory.csv."""

from __future__ import annotations

import csv
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
GROUPS = {"fs", "shell", "subprocess", "sandbox", "terminal", "ssh", "lsp", "web", "mcp", "ptc-runtime"}


def require(condition: bool, message: str) -> None:
    if not condition:
        raise AssertionError(message)


def main() -> None:
    data = json.loads((HERE / "integration-readiness.json").read_text())
    facts = data["verified_facts"]
    scopes = facts["scopes"]
    require(data["lane"] == "integration-tools-execution", "wrong lane")
    require(facts["scope_count"] == len(scopes), "scope count mismatch")
    require(all(row["group"] in GROUPS for row in scopes), "unexpected group")
    require(all(row["target_scope"].startswith("rust/crates/") for row in scopes), "non-crate scope leaked in")
    require(len({row["target_scope"] for row in scopes}) == len(scopes), "duplicate target scope")
    require(facts["placeholder_scope_count"] == len(facts["placeholder_scopes"]), "placeholder count mismatch")
    require(all(row["mod_placeholder"] for row in facts["placeholder_scopes"]), "non-placeholder listed as placeholder")
    overlap = facts["support_overlap_in_lane_ui_conversation_tools"]
    require(all(row["ownership_status"] == "reassigned_to_support_lane" for row in overlap), "bad overlap row")
    require(all(row["changed_in_visible_branch"] for row in overlap), "overlap row not changed")
    for lane, visibility in facts["branch_visibility"].items():
        require(visibility["expected_refs"], f"{lane}: no expected refs")
        require(not visibility["visible_refs"], f"{lane}: expected absence changed; refresh the report")
    levels = facts["oracle_dependency_levels"]
    flat = [package["name"] for level in levels for package in level["packages"]]
    require(len(flat) == len(set(flat)), "duplicate package in dependency levels")
    require("packages/ssh/ssh" in [package["source"] for level in levels for package in level["packages"]], "ssh missing")
    rows = list(csv.DictReader((HERE / "scope-inventory.csv").open()))
    require(len(rows) == len(scopes), "CSV scope count mismatch")
    require({row["target_scope"] for row in rows} == {row["target_scope"] for row in scopes}, "CSV/JSON scope mismatch")
    print(f"validated {len(scopes)} scopes, {len(overlap)} support overlaps, {len(facts['placeholder_scopes'])} placeholders")


if __name__ == "__main__":
    main()
