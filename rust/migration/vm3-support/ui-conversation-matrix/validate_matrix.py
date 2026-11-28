#!/usr/bin/env python3
"""Validate conversation_matrix.json citation and inventory integrity.

Read-only validation: oracle citations are checked against the local oracle
checkout; native citations are checked with `git show <ref>:<path>` in the
rewrite checkout. This script never mutates either repository.
"""
import json
import subprocess
import sys
from pathlib import Path

BASE = Path(__file__).resolve().parent
MATRIX = BASE / "conversation_matrix.json"
ORACLE = Path("/Users/devin/repos/deepseek-harness")
NATIVE_REPO = Path("/Users/devin/repos/deepseek-harness-gpui")
REQUIRED_CATEGORIES = {
    "screen/shell",
    "composer",
    "transcript/projection",
    "transcript/streaming",
    "transcript/tools",
    "transcript/markdown",
    "transcript/rendering",
    "transcript/interaction",
    "approvals",
    "feedback",
    "user questions",
    "composition machinery",
}


def fail(errors, row_id, message):
    errors.append(f"{row_id}: {message}")


def source_lines(citation):
    path = citation["path"]
    if citation["system"] == "oracle":
        target = ORACLE / path
        if not target.is_file():
            raise ValueError(f"missing oracle file {path}")
        return target.read_text(errors="ignore").splitlines()
    ref = citation["ref"]
    proc = subprocess.run(
        ["git", "-C", str(NATIVE_REPO), "show", f"{ref}:{path}"],
        check=False,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    if proc.returncode != 0:
        raise ValueError(f"missing native {ref}:{path}: {proc.stderr.strip()}")
    return proc.stdout.splitlines()


def validate():
    data = json.loads(MATRIX.read_text())
    errors = []
    rows = data.get("rows", [])
    if not rows:
        errors.append("matrix has no rows")
    ids = set()
    categories = set()
    for row in rows:
        rid = row.get("id", "<missing-id>")
        if rid in ids:
            fail(errors, rid, "duplicate id")
        ids.add(rid)
        categories.add(row.get("category", ""))
        for field in ["screen_control", "oracle_behavior_fact", "native_state", "integration_state", "parity", "confidence", "gaps"]:
            if field not in row:
                fail(errors, rid, f"missing field {field}")
        if not row.get("oracle_citations"):
            fail(errors, rid, "row has no oracle citation")
        if row.get("parity") not in {"high", "medium", "low", "none"}:
            fail(errors, rid, "unknown parity")
        if row.get("parity") in {"high", "medium", "low"} and not row.get("native_citations"):
            fail(errors, rid, "nonzero parity lacks native citation")
        for kind in ["oracle_citations", "native_citations"]:
            for index, cit in enumerate(row.get(kind, [])):
                prefix = f"{kind}[{index}]"
                expected_system = "oracle" if kind == "oracle_citations" else "native"
                if cit.get("system") != expected_system:
                    fail(errors, rid, f"{prefix} wrong system")
                    continue
                try:
                    lines = source_lines(cit)
                except Exception as exc:
                    fail(errors, rid, f"{prefix} {exc}")
                    continue
                start, end = cit.get("lines", [0, 0])
                if start < 1 or end < start or end > len(lines):
                    fail(errors, rid, f"{prefix} invalid line range {start}-{end} for {len(lines)} lines")
                    continue
                expect = cit.get("expect", "")
                if expect:
                    window = "\n".join(lines[start - 1:end])
                    if expect not in window:
                        fail(errors, rid, f"{prefix} expected text {expect!r} absent in {cit.get('path')}:{start}-{end}")
    missing_categories = REQUIRED_CATEGORIES - categories
    if missing_categories:
        errors.append("missing required categories: " + ", ".join(sorted(missing_categories)))
    if len(rows) < 35:
        errors.append(f"inventory too shallow: {len(rows)} rows")
    for artifact in ["README.md", "conversation_matrix.json", "conversation_matrix.csv", "validate_matrix.py"]:
        if not (BASE / artifact).is_file():
            errors.append(f"missing artifact {artifact}")
    if errors:
        for error in errors:
            print("ERROR", error)
        return 1
    print(f"OK: {len(rows)} rows, {len(categories)} categories, citations resolve")
    return 0


if __name__ == "__main__":
    sys.exit(validate())
