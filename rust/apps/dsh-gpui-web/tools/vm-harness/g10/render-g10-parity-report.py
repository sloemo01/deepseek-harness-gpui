#!/usr/bin/env python3
"""Render the committed goal-10.4/10.5 evidence JSON files as Markdown tables."""
import argparse, json
from pathlib import Path


def load(path):
    return json.loads(Path(path).read_text())


def yesno(value):
    if value is True: return "yes"
    if value is False: return "no"
    return "n/a"


def render(tool_results, client_results):
    lines = []
    lines.append("# Goal 10.4/10.5 oracle parity results")
    lines.append("")
    lines.append("Status as of 2026-12-09. Generated from the committed evidence JSON; prose causes and coverage limits are maintained in this file.")
    lines.append("")
    lines.append("## 10.4 tool execution")
    lines.append("")
    lines.append("| scenario | verdict | diffs | durable event types |")
    lines.append("|---|---:|---:|---|")
    for row in tool_results["scenarios"]:
        lines.append("| `{}` | {} | {} | {} |".format(
            row["scenario"], row["status"], row.get("diffCount", "n/a"),
            ", ".join(row.get("durableEventTypes") or []) or "none",
        ))
    lines.append("")
    lines.append("## 10.5 client halves")
    lines.append("")
    counts = client_results.get("counts") or {}
    lines.append("Rows: {}; counts: {}.".format(
        client_results.get("rowCount", len(client_results.get("rows") or [])),
        ", ".join(f"{key} {counts[key]}" for key in sorted(counts)),
    ))
    lines.append("")
    lines.append("| ledger row | mode | verdict | activation | oracle slots | native slots | env equal | content evidence |")
    lines.append("|---|---|---|---|---:|---:|---|---|")
    for row in client_results.get("rows") or []:
        label = row["repo"] + ("" if row.get("dir") in ("", ".") else " `" + row["dir"] + "`")
        probes = row.get("probes") or {}
        lines.append("| {} | {} | {} | {} | {} | {} | {} | {} |".format(
            label,
            row.get("clientLoadMode") or "",
            row.get("verdict") or "",
            row.get("surfaceActivation") or "",
            len(row.get("oracleSlots") or []),
            len(row.get("nativeSlots") or []),
            yesno((row.get("equalities") or {}).get("environment")),
            probes.get("contentEvidence") or "n/a",
        ))
    lines.append("")
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--tool-results", required=True)
    parser.add_argument("--client-results", required=True)
    parser.add_argument("--output", required=True)
    args = parser.parse_args()
    text = render(load(args.tool_results), load(args.client_results))
    Path(args.output).write_text(text + "\n")


if __name__ == "__main__":
    main()
