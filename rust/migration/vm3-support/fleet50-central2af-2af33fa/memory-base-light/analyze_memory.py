#!/usr/bin/env python3
"""Analyze fleet50 memory-base-light measure-raw.json into machine-readable gates."""
import json, sys
from pathlib import Path

art = Path(sys.argv[1] if len(sys.argv) > 1 else "/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/memory-base-light")
raw = json.loads((art / "measure-raw.json").read_text())
startup = [s for s in raw["samples"] if s.get("phase") == "startup"]
quiescent = [s for s in raw["samples"] if s.get("phase") == "quiescent"]
light = raw.get("light_use_samples", [])

def peak(rows):
    return max(rows, key=lambda s: s["total_mib"], default=None)

def comm_breakdown(sample):
    out = {}
    for p in sample.get("processes", []):
        comm = p.get("comm", "")
        command = p.get("command", "")
        if "dsh-gpui" in comm:
            key = "dsh-gpui"
        elif comm == "dsh":
            key = "dsh-host"
        elif "legacy-payload-materializer" in command:
            key = "node-materializer"
        elif "npm" in command:
            key = "npm-install"
        elif "node" in comm:
            key = "node-worker"
        else:
            key = comm
        out[key] = round(out.get(key, 0) + p["rss_mib"], 1)
    return out

startup_peak = peak(startup)
q_first = quiescent[0] if quiescent else None
q_last = quiescent[-1] if quiescent else None
q_peak = peak(quiescent)
light_peak = peak(light)
light_final = light[-1] if light else None
q_growth = round((q_last["total_mib"] - q_first["total_mib"]), 1) if q_first and q_last else 0
steady_breakdown = comm_breakdown(q_last) if q_last else {}
light_final_breakdown = comm_breakdown(light_final) if light_final else {}
npm_rows = []
for s in startup:
    for p in s.get("processes", []):
        text = (p.get("comm", "") + " " + p.get("command", ""))
        if "npm" in text or "addon-serialize" in text or "sherpa" in text or "typescript" in text:
            npm_rows.append({"utc": s["utc"], "elapsed_ms": s["elapsed_ms"], "total_mib": s["total_mib"], "process": p})

analysis = {
    "schema": "fleet50-memory-base-light-analysis-v1",
    "launch_time_utc": raw.get("launch_time_utc"),
    "backend_ready": raw.get("backend_ready"),
    "backend_ready_checked_at_utc": raw.get("backend_ready_checked_at_utc"),
    "shell_pid": raw.get("shell_pid"),
    "sample_counts": {"startup": len(startup), "quiescent": len(quiescent), "light_use": len(light)},
    "startup_peak": startup_peak,
    "quiescent_first": q_first,
    "quiescent_last": q_last,
    "quiescent_peak": q_peak,
    "quiescent_growth_mib": q_growth,
    "steady_breakdown_mib": steady_breakdown,
    "light_use_peak": light_peak,
    "light_use_final": light_final,
    "light_use_final_breakdown_mib": light_final_breakdown,
    "npm_or_payload_process_evidence": npm_rows[:80],
    "cleanup_remaining_count": len(raw.get("cleanup_remaining", [])),
    "cleanup_remaining": raw.get("cleanup_remaining", []),
}
checks = [
    {
        "check": "backend_ready",
        "pass": bool(raw.get("backend_ready")),
        "detail": "desktop backend log contained Ready" if raw.get("backend_ready") else "desktop backend Ready not observed",
    },
    {
        "check": "whole_app_rss_base_under_150mib",
        "pass": bool(q_peak and q_peak["total_mib"] <= 150.0),
        "detail": f"quiescent peak {q_peak['total_mib'] if q_peak else 0} MiB vs 150 MiB budget; final {q_last['total_mib'] if q_last else 0} MiB; breakdown {steady_breakdown}",
    },
    {
        "check": "whole_app_rss_light_use_under_150mib",
        "pass": bool(light_peak and light_peak["total_mib"] <= 150.0),
        "detail": f"light-use peak {light_peak['total_mib'] if light_peak else 0} MiB vs 150 MiB budget; final {light_final['total_mib'] if light_final else 0} MiB",
    },
    {
        "check": "quiescent_growth_under_16mib",
        "pass": q_growth <= 16.0,
        "detail": f"{q_growth} MiB growth from first to last quiescent sample",
    },
    {
        "check": "process_tree_cleanup",
        "pass": len(raw.get("cleanup_remaining", [])) == 0,
        "detail": f"{len(raw.get('cleanup_remaining', []))} remaining processes after SIGTERM teardown",
    },
]
analysis["pass_fail_matrix"] = checks
(art / "analysis.json").write_text(json.dumps(analysis, indent=1))
print(json.dumps({"checks": checks, "quiescent_last_mib": q_last["total_mib"] if q_last else None, "light_peak_mib": light_peak["total_mib"] if light_peak else None, "startup_peak_mib": startup_peak["total_mib"] if startup_peak else None}, indent=1))
