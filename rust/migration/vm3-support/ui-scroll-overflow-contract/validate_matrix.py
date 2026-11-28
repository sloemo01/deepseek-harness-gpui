#!/usr/bin/env python3
"""Validate the scroll/overflow contract matrix shape and citation line ranges.

This is a static support-lane checker. It does not compile or mutate either repository.
"""
import argparse
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_MATRIX = os.path.join(HERE, "scroll-overflow-validation-matrix.json")
DEFAULT_ORACLE = "/Users/devin/repos/deepseek-harness"
REQUIRED_ENTRY_FIELDS = {
    "id", "surface", "category", "priority", "oracle_contract_summary", "target_scopes",
    "evidence", "oracle_facts_verified", "parity_expectation_inference", "suggested_validation_steps", "fact_status",
}


def fail(errors, message):
    errors.append(message)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--matrix", default=DEFAULT_MATRIX)
    parser.add_argument("--oracle-root", default=DEFAULT_ORACLE)
    parser.add_argument("--skip-file-existence", action="store_true")
    args = parser.parse_args()

    errors = []
    try:
        with open(args.matrix, encoding="utf-8") as f:
            data = json.load(f)
    except Exception as exc:
        print(json.dumps({"ok": False, "errors": [f"cannot read matrix: {exc}"]}, indent=2))
        return 2

    if data.get("schema_version") != 1:
        fail(errors, "schema_version must be 1")
    entries = data.get("entries")
    if not isinstance(entries, list) or not entries:
        fail(errors, "entries must be a non-empty list")
        entries = []

    ids = set()
    citation_count = 0
    for index, entry in enumerate(entries):
        label = entry.get("id", f"<entry {index}>")
        missing = REQUIRED_ENTRY_FIELDS - set(entry)
        if missing:
            fail(errors, f"{label}: missing fields {sorted(missing)}")
            continue
        if entry["id"] in ids:
            fail(errors, f"{label}: duplicate id")
        ids.add(entry["id"])
        if not entry["target_scopes"] or not all(str(s).startswith("rust/crates/client/") for s in entry["target_scopes"]):
            fail(errors, f"{label}: target_scopes must be non-empty rust/crates/client paths")
        if not entry["oracle_facts_verified"]:
            fail(errors, f"{label}: oracle_facts_verified must not be empty")
        if not entry["suggested_validation_steps"]:
            fail(errors, f"{label}: suggested_validation_steps must not be empty")
        if "inference" not in entry["fact_status"] or "verified" not in entry["fact_status"]:
            fail(errors, f"{label}: fact_status must distinguish verified facts from inference")
        if not entry["evidence"]:
            fail(errors, f"{label}: evidence must not be empty")
        for c in entry["evidence"]:
            citation_count += 1
            path = c.get("path", "")
            a = c.get("line_start")
            b = c.get("line_end")
            if not path.startswith("packages/client/"):
                fail(errors, f"{label}: citation path is not packages/client/: {path}")
            if not isinstance(a, int) or not isinstance(b, int) or a < 1 or b < a:
                fail(errors, f"{label}: invalid citation line range {path}:{a}-{b}")
                continue
            if args.skip_file_existence:
                continue
            full = os.path.join(args.oracle_root, path)
            if not os.path.isfile(full):
                fail(errors, f"{label}: missing oracle file {path}")
                continue
            with open(full, encoding="utf-8") as f:
                line_count = sum(1 for _ in f)
            if b > line_count:
                fail(errors, f"{label}: citation {path}:{a}-{b} exceeds file length {line_count}")

    report = {
        "ok": not errors,
        "matrix": args.matrix,
        "oracle_root": args.oracle_root,
        "entry_count": len(entries),
        "citation_count": citation_count,
        "errors": errors,
    }
    print(json.dumps(report, indent=2))
    return 0 if not errors else 1


if __name__ == "__main__":
    sys.exit(main())
