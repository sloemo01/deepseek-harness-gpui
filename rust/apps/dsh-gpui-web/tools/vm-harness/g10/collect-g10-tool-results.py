#!/usr/bin/env python3
"""Collect per-scenario tool-parity comparator reports into one committable JSON file."""
import argparse, json, time
from pathlib import Path


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("root")
    parser.add_argument("output")
    args = parser.parse_args()
    root = Path(args.root)
    scenarios = []
    for report_path in sorted(root.glob("*/report.json")):
        try:
            report = json.loads(report_path.read_text())
        except Exception:
            continue
        summary_path = report_path.parent / "summary.json"
        summary = {}
        if summary_path.exists():
            try: summary = json.loads(summary_path.read_text())
            except Exception: summary = {}
        scenarios.append({
            "scenario": report.get("scenarioId") or report_path.parent.name,
            "status": report.get("status"),
            "diffCount": report.get("diffCount"),
            "inputErrors": report.get("inputErrors") or [],
            "durableEventTypes": (report.get("surfaces") or {}).get("durableEventTypes") or [],
            "oracleProbe": bool(((summary.get("oracleRun") or {}).get("drive") or {}).get("status", {}).get("probe")),
            "nativeFrame": bool((summary.get("nativeRun") or {}).get("frameExists")),
            "oracleApprovalSeen": bool(((summary.get("oracleRun") or {}).get("drive") or {}).get("status", {}).get("approvalSeen")),
            "nativeApprovalStatus": (summary.get("nativeRun") or {}).get("approvalStatus"),
        })
    payload = {
        "schema": "dsh.tool-execution.results/v1",
        "capturedAt": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "scenarioCount": len(scenarios),
        "counts": {},
        "scenarios": scenarios,
    }
    for row in scenarios:
        key = str(row.get("status"))
        payload["counts"][key] = payload["counts"].get(key, 0) + 1
    out = Path(args.output)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(payload, indent=2, sort_keys=True) + "\n")

if __name__ == "__main__":
    main()
