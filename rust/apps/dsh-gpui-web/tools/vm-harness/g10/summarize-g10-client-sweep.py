#!/usr/bin/env python3
"""Compact a g10 client-half sweep into committable evidence."""
import json, os, sys
from pathlib import Path


def load_jsonl(path):
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text().splitlines() if line.strip()]


def slot_rows(compare, side):
    rows = []
    for row in compare.get(side + "Registrations") or []:
        rows.append({
            "slot": row.get("name"), "method": row.get("method"), "id": row.get("id"),
            "key": row.get("key"), "label": row.get("label"), "component": row.get("hasComponent"),
        })
    if rows:
        return rows
    for row in compare.get(side + "Owned") or []:
        for occupant in row.get("occupants") or []:
            rows.append({
                "slot": row.get("name"), "method": "occupant", "id": occupant.get("id"),
                "key": occupant.get("key"), "order": occupant.get("order"), "active": occupant.get("active"),
            })
    return rows


def env_summary(delta):
    delta = delta or {}
    out = {}
    styles = delta.get("styles") or []
    if styles:
        out["styles"] = [{"plugin": row.get("plugin"), "id": row.get("id"), "length": row.get("length")} for row in styles]
    for key in ("htmlAttrs", "cssVars", "bodyBackgroundImage"):
        if key in delta:
            out[key] = delta[key]
    return out


def summarize_record(record):
    compare = record.get("compare") or {}
    install = record.get("install") or {}
    verdict = compare.get("structural") or ("harness-error" if record.get("harnessError") else "install-error")
    return {
        "repo": record.get("repo"),
        "dir": record.get("dir", "."),
        "clientLoadMode": compare.get("client_load_mode"),
        "verdict": verdict,
        "install": {"ok": install.get("ok"), "reason": install.get("reason"), "packages": install.get("packages"), "slotNames": install.get("slotNames")},
        "harnessError": record.get("harnessError"),
        "surfaceActivation": record.get("surfaceActivation"),
        "equalities": {
            "owned": compare.get("ownedEqual"),
            "registrations": compare.get("registrationsEqual"),
            "environment": compare.get("environmentEqual"),
            "content": compare.get("contentEqual"),
            "probeContent": compare.get("probeContentEqual"),
        },
        "probes": {"oracle": compare.get("oracleProbe"), "native": compare.get("nativeProbe"), "nativeSurfaces": compare.get("nativeSurfaceCount"), "contentEvidence": compare.get("contentEvidence")},
        "oracleSlots": slot_rows(compare, "oracle"),
        "nativeSlots": slot_rows(compare, "native"),
        "oracleContent": compare.get("oracleContent"),
        "nativeContent": compare.get("nativeContent"),
        "oracleEnvironment": env_summary(compare.get("oracleEnvironmentDelta")),
        "nativeEnvironment": env_summary(compare.get("nativeEnvironmentDelta")),
        "elapsedSeconds": record.get("elapsedSeconds"),
    }


def main():
    root = Path(sys.argv[1] if len(sys.argv) > 1 else os.environ.get("G10_CLIENT_OUT", "/Users/devin/dsh-test/g10-client-sweep"))
    out = Path(sys.argv[2]) if len(sys.argv) > 2 else root / "client-half-results.json"
    record_files = sorted(root.glob("*/record.json"))
    if record_files:
        records = [json.loads(path.read_text()) for path in record_files]
    else:
        records = load_jsonl(root / "sweep-results.jsonl")
    rows = [summarize_record(record) for record in records]
    counts = {}
    for row in rows:
        counts[row["verdict"]] = counts.get(row["verdict"], 0) + 1
    payload = {"schema": "dsh.client-half.results/v1", "rowCount": len(rows), "counts": counts, "rows": rows}
    out.write_text(json.dumps(payload, indent=2) + "\n")
    print(json.dumps({"out": str(out), "rows": len(rows), "counts": counts}, separators=(",", ":")))


if __name__ == "__main__":
    main()
