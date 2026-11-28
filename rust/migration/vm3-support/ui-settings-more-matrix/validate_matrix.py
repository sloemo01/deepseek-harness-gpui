#!/usr/bin/env python3
"""Validate the Settings/More parity inventory without touching either repository."""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
MATRIX = HERE / "matrix.json"
REQUIRED_SURFACE_FIELDS = {"id", "kind", "hierarchy", "availability", "evidenceType", "evidence", "controls", "edgeStates"}
REQUIRED_CONTROL_FIELDS = {"id", "label", "control", "behavior", "states", "evidence"}
ALLOWED_EVIDENCE_TYPES = {"verified", "inference"}


def fail(message: str) -> None:
    print(f"ERROR: {message}")
    raise SystemExit(1)


def stable_token(symbol: str) -> str:
    """Extract a durable identifier-ish token from a citation symbol."""
    quoted = re.findall(r"['\"]([A-Za-z][A-Za-z0-9_.:-]{2,})['\"]", symbol)
    if quoted:
        return max(quoted, key=len)
    named = re.findall(r"\b(?:function|const|export function)\s+([A-Za-z_$][A-Za-z0-9_$]*)", symbol)
    if named:
        return named[0]
    identifiers = re.findall(r"\b[A-Za-z_$][A-Za-z0-9_$]{3,}\b", symbol)
    stop = {"function", "const", "export", "aria", "open", "line", "symbol", "target"}
    identifiers = [item for item in identifiers if item not in stop]
    return max(identifiers, key=len) if identifiers else ""


def walk_controls(surface: dict[str, Any]) -> list[dict[str, Any]]:
    controls = surface.get("controls")
    return controls if isinstance(controls, list) else []


def main() -> int:
    if not MATRIX.exists():
        fail("matrix.json is missing")
    try:
        data = json.loads(MATRIX.read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        fail(f"matrix.json is invalid JSON: {error}")

    oracle = Path(data.get("oracleRoot", ""))
    if not oracle.is_dir():
        fail(f"oracleRoot is not a directory: {oracle}")

    surfaces = data.get("surfaces")
    if not isinstance(surfaces, list) or not surfaces:
        fail("surfaces must be a non-empty list")

    ids: set[str] = set()
    control_count = 0
    evidence_count = 0
    missing_symbol_evidence: list[str] = []

    def check_evidence(items: Any, owner: str) -> None:
        nonlocal evidence_count
        if not isinstance(items, list) or not items:
            fail(f"{owner} has no evidence list")
        for index, item in enumerate(items):
            if not isinstance(item, dict):
                fail(f"{owner} evidence[{index}] is not an object")
            path_value = item.get("path")
            if not isinstance(path_value, str) or not path_value:
                fail(f"{owner} evidence[{index}] lacks a path")
            source = oracle / path_value
            if not source.is_file():
                fail(f"{owner} evidence[{index}] path does not exist: {path_value}")
            line = item.get("line")
            if not isinstance(line, int) or line < 1:
                fail(f"{owner} evidence[{index}] lacks a positive integer line")
            symbol = item.get("symbol")
            if not isinstance(symbol, str) or not symbol:
                fail(f"{owner} evidence[{index}] lacks a symbol")
            token = stable_token(symbol)
            if token:
                try:
                    text = source.read_text(encoding="utf-8", errors="replace")
                except OSError as error:
                    fail(f"cannot read {path_value}: {error}")
                if token not in text:
                    missing_symbol_evidence.append(f"{owner}: {path_value}:{line} token {token!r} not found")
            evidence_count += 1

    for surface_index, surface in enumerate(surfaces):
        if not isinstance(surface, dict):
            fail(f"surface[{surface_index}] is not an object")
        missing = REQUIRED_SURFACE_FIELDS - set(surface)
        if missing:
            fail(f"surface[{surface_index}] missing fields: {sorted(missing)}")
        surface_id = surface["id"]
        if surface_id in ids:
            fail(f"duplicate surface id: {surface_id}")
        ids.add(surface_id)
        if surface["evidenceType"] not in ALLOWED_EVIDENCE_TYPES:
            fail(f"{surface_id} has invalid evidenceType {surface['evidenceType']!r}")
        check_evidence(surface["evidence"], f"surface {surface_id}")

        control_ids: set[str] = set()
        for control_index, control in enumerate(walk_controls(surface)):
            if not isinstance(control, dict):
                fail(f"{surface_id} control[{control_index}] is not an object")
            missing_control = REQUIRED_CONTROL_FIELDS - set(control)
            if missing_control:
                fail(f"{surface_id} control[{control_index}] missing fields: {sorted(missing_control)}")
            control_id = control["id"]
            if control_id in control_ids:
                fail(f"duplicate control id {control_id!r} in surface {surface_id}")
            control_ids.add(control_id)
            if not isinstance(control["states"], list):
                fail(f"{surface_id}/{control_id} states is not a list")
            check_evidence(control["evidence"], f"control {surface_id}/{control_id}")
            control_count += 1

    extensions = data.get("extensionPoints")
    if not isinstance(extensions, list) or len(extensions) < 5:
        fail("extensionPoints must list the major dynamic slots/targets")
    if not isinstance(data.get("verifiedNonFacts"), list):
        fail("verifiedNonFacts must be a list")
    if not isinstance(data.get("inferences"), list):
        fail("inferences must be a list")

    print(f"OK: {len(surfaces)} surfaces, {control_count} controls, {evidence_count} evidence citations")
    if missing_symbol_evidence:
        print("WARNING: evidence files exist but these symbol tokens were not found; inspect citations before treating lines as exact:")
        for item in missing_symbol_evidence:
            print(f"  - {item}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
