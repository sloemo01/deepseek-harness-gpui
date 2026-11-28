#!/usr/bin/env python3
"""Self-contained structural validator for fixtures.json and contract.json.

This validates the fixture corpus itself; it does not compile or execute either
the TypeScript oracle or the Rust migration target.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent
FIXTURES = ROOT / "fixtures.json"
CONTRACT = ROOT / "contract.json"
ORACLE = Path("/Users/devin/repos/deepseek-harness")

errors: list[str] = []


def fail(message: str) -> None:
    errors.append(message)


def load(path: Path) -> Any:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except Exception as exc:  # noqa: BLE001 - validation reports every parse failure uniformly
        fail(f"{path.name}: invalid JSON: {exc}")
        return None


def entry_range(entry: dict[str, Any]) -> tuple[int, int]:
    first = entry.get("seq")
    last = entry.get("lastSeq", first)
    if not isinstance(first, int) or first < 0:
        fail(f"entry has invalid seq: {entry!r}")
        return (0, -1)
    if not isinstance(last, int) or last < first:
        fail(f"entry has inverted/invalid range: {entry!r}")
        return (first, first - 1)
    return (first, last)


def check_contiguous(entries: list[dict[str, Any]], owner: str) -> None:
    if not entries:
        return
    previous_last: int | None = None
    for entry in entries:
        first, last = entry_range(entry)
        if previous_last is not None and first != previous_last + 1:
            fail(f"{owner}: entries are discontinuous at {entry!r}")
        previous_last = last


def check_unique(values: list[str], owner: str) -> None:
    duplicates = sorted({value for value in values if values.count(value) > 1})
    if duplicates:
        fail(f"{owner}: duplicate ids: {', '.join(duplicates)}")


def validate_fixtures(data: dict[str, Any]) -> None:
    scenarios = data.get("scenarios")
    if not isinstance(scenarios, list) or not scenarios:
        fail("fixtures.json: scenarios must be a non-empty list")
        return
    check_unique([str(s.get("id")) for s in scenarios if isinstance(s, dict)], "fixtures scenarios")
    for scenario in scenarios:
        if not isinstance(scenario, dict):
            fail("fixtures scenario is not an object")
            continue
        sid = scenario.get("id", "<missing>")
        kind = scenario.get("kind")
        if not isinstance(sid, str) or not sid:
            fail("fixture scenario missing id")
        if not isinstance(kind, str):
            fail(f"{sid}: missing kind")
        for evidence in scenario.get("verifiedFrom", []):
            if not isinstance(evidence, str) or ":" not in evidence:
                fail(f"{sid}: malformed evidence reference {evidence!r}")
        for generation in scenario.get("generations", []):
            for frame in generation.get("frames", []):
                if frame.get("type") == "opened":
                    page = frame.get("page")
                    if not isinstance(page, dict):
                        fail(f"{sid}: opened frame lacks page")
                        continue
                    entries = page.get("entries")
                    if not isinstance(entries, list):
                        fail(f"{sid}: opened page lacks entries")
                        continue
                    check_contiguous(entries, f"{sid} opening page")
                    if entries:
                        _, tail = entry_range(entries[-1])
                        if tail != frame.get("cursor"):
                            fail(f"{sid}: opening page tail {tail} != cursor {frame.get('cursor')}")
        for page in scenario.get("pages", []):
            entries = page.get("entries", [])
            if isinstance(entries, list):
                check_contiguous(entries, f"{sid} scripted page {page.get('marker')}")
        expected = scenario.get("expected", {})
        for publication in expected.get("publications", []):
            if publication.get("type") in {"replace", "prepend"}:
                entries = publication.get("entries", [])
                if isinstance(entries, list):
                    check_contiguous(entries, f"{sid} expected {publication.get('type')}")
        if kind == "backoff":
            defaults = scenario.get("defaults", {})
            base = defaults.get("backoffBaseMs")
            factor = defaults.get("backoffFactor")
            maximum = defaults.get("backoffMaxMs")
            for row in scenario.get("attempts", []):
                attempt = row.get("attempt")
                cap = row.get("capMs")
                if not all(isinstance(v, (int, float)) for v in (attempt, cap, base, factor, maximum)):
                    fail(f"{sid}: non-numeric backoff row {row!r}")
                    continue
                wanted = min(maximum, base * factor ** max(0, attempt - 1))
                if cap != wanted:
                    fail(f"{sid}: attempt {attempt} cap {cap} != {wanted}")
                low, high = row.get("delayMsRange", [None, None])
                if low != cap / 2 or high != cap or low >= high:
                    fail(f"{sid}: attempt {attempt} delay range must be [cap/2, cap)")


def validate_contract(data: dict[str, Any]) -> None:
    facts = data.get("facts")
    if not isinstance(facts, list) or not facts:
        fail("contract.json: facts must be a non-empty list")
        return
    check_unique([str(f.get("id")) for f in facts if isinstance(f, dict)], "contract facts")
    for fact in facts:
        if not isinstance(fact, dict):
            fail("contract fact is not an object")
            continue
        fid = fact.get("id", "<missing>")
        if fact.get("status") != "verified":
            fail(f"{fid}: facts must be marked verified")
        if not fact.get("statement"):
            fail(f"{fid}: missing statement")
        evidence = fact.get("evidence")
        if not isinstance(evidence, list) or not evidence:
            fail(f"{fid}: missing evidence")
            continue
        for item in evidence:
            path = item.get("path") if isinstance(item, dict) else None
            lines = item.get("lines") if isinstance(item, dict) else None
            if not isinstance(path, str) or not isinstance(lines, str):
                fail(f"{fid}: malformed evidence item {item!r}")
                continue
            if ORACLE.exists() and not (ORACLE / path).is_file():
                fail(f"{fid}: oracle evidence file absent: {path}")
            parts = lines.split("-")
            if len(parts) != 2 or not all(part.isdigit() and int(part) > 0 for part in parts):
                fail(f"{fid}: evidence lines must be positive start-end: {lines}")
    for inference in data.get("inferencesAndPortingGuidance", []):
        if inference.get("status") != "inference-from-verified-shape":
            fail(f"inference {inference.get('id')}: wrong status marker")


def main() -> int:
    fixtures = load(FIXTURES)
    contract = load(CONTRACT)
    if isinstance(fixtures, dict):
        validate_fixtures(fixtures)
    if isinstance(contract, dict):
        validate_contract(contract)
    if errors:
        for error in errors:
            print(f"ERROR: {error}", file=sys.stderr)
        return 1
    print("fixtures.json and contract.json structural validation passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
