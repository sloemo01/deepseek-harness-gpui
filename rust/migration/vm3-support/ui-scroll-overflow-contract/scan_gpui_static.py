#!/usr/bin/env python3
"""Static, read-only GPUI target-scope scan for scroll/overflow contract evidence.

This is intentionally heuristic: keyword hits are leads for human validation, not proof of
behavioral parity. It never compiles, writes to, or mutates the target checkout.
"""
import argparse
import datetime
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_MATRIX = os.path.join(HERE, "scroll-overflow-validation-matrix.json")
DEFAULT_TARGET = "/Users/devin/repos/deepseek-harness-gpui"

KEYWORDS = {
    "scroll": ["scroll", "scroll_top", "scrolltop", "scroll_handle", "scroll_to", "overflow"],
    "pinning": ["bottom", "tail", "follow", "pin", "anchor"],
    "virtualization": ["virtual", "uniform_list", "list_state", "overscan", "measure"],
    "truncation": ["ellipsis", "truncate", "text_overflow", "nowrap", "marquee"],
    "wrapping": ["wrap", "overflow_wrap", "word_break", "pre_wrap", "anywhere"],
    "resizing": ["resize", "drag", "width", "pointer", "clamp"],
    "sidebar": ["sidebar", "rightbar", "drawer", "collapsed"],
}


def scan_file(path):
    try:
        with open(path, encoding="utf-8") as f:
            text = f.read().lower()
    except UnicodeDecodeError:
        return None, {}
    return text, {name: [kw for kw in kws if kw in text] for name, kws in KEYWORDS.items()}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--matrix", default=DEFAULT_MATRIX)
    parser.add_argument("--target-root", default=DEFAULT_TARGET)
    parser.add_argument("--output", default=None, help="optional JSON output path; stdout is always written")
    args = parser.parse_args()

    with open(args.matrix, encoding="utf-8") as f:
        matrix = json.load(f)
    scopes = sorted({scope for entry in matrix["entries"] for scope in entry["target_scopes"]})

    scope_reports = []
    for scope in scopes:
        root = os.path.join(args.target_root, scope)
        report = {"target_scope": scope, "exists": os.path.isdir(root), "rust_file_count": 0, "placeholder_file_count": 0, "keyword_hits": {}}
        if os.path.isdir(root):
            for dirpath, _, filenames in os.walk(root):
                for filename in filenames:
                    if not filename.endswith(".rs"):
                        continue
                    path = os.path.join(dirpath, filename)
                    rel = os.path.relpath(path, args.target_root)
                    report["rust_file_count"] += 1
                    text, hits = scan_file(path)
                    if text is None:
                        continue
                    if "replace this placeholder with the rust implementation owned by this unit." in text:
                        report["placeholder_file_count"] += 1
                    nonzero = {k: v for k, v in hits.items() if v}
                    if nonzero:
                        report["keyword_hits"][rel] = nonzero
        if report["rust_file_count"] == 0:
            state = "missing_or_no_rust_files"
        elif report["placeholder_file_count"] == report["rust_file_count"]:
            state = "placeholder_only"
        elif report["keyword_hits"]:
            state = "keyword_evidence_unvalidated"
        else:
            state = "no_keyword_evidence"
        report["static_scan_state"] = state
        scope_reports.append(report)

    entries = []
    by_scope = {}
    for report in scope_reports:
        by_scope[report["target_scope"]] = report["static_scan_state"]
    for entry in matrix["entries"]:
        states = sorted({by_scope.get(scope, "missing_or_no_rust_files") for scope in entry["target_scopes"]})
        entries.append({
            "id": entry["id"],
            "target_scopes": entry["target_scopes"],
            "static_scan_states": states,
            "interpretation": "heuristic static lead only; perform the manual validation steps in the matrix",
        })

    output = {
        "generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "target_root": args.target_root,
        "matrix": args.matrix,
        "warning": "Keyword presence is not parity proof; absence is not proof of absence. This scanner is a static triage aid.",
        "scope_reports": scope_reports,
        "entry_reports": entries,
    }
    rendered = json.dumps(output, indent=2)
    print(rendered)
    if args.output:
        with open(args.output, "w", encoding="utf-8") as f:
            f.write(rendered + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
