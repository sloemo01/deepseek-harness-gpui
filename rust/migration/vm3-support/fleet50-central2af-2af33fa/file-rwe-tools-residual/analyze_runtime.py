#!/usr/bin/env python3
"""Classify fleet50 RWE runtime evidence into the pass/fail matrix."""
import json, os, sys

ART = "/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/file-rwe-tools-residual"
out = {"confirmations": {}, "matrix_rows": []}

# 1. tool-chain trace: wire tools payload
trace_path = os.path.join(ART, "tool-chain-trace.jsonl")
wire_tools = None
wire_events = []
if os.path.exists(trace_path):
    for line in open(trace_path):
        try: row = json.loads(line)
        except Exception: continue
        wire_events.append(row)
        data = row.get("data") or {}
        tools = data.get("tools")
        if isinstance(tools, list) and wire_tools is None:
            wire_tools = tools
out["wire_event_count"] = len(wire_events)
if wire_tools is not None:
    names = [t.get("name") for t in wire_tools if isinstance(t, dict)]
    out["wire_tool_names"] = names
    for t in wire_tools:
        if isinstance(t, dict) and t.get("name") in ("read", "write", "edit"):
            props = ((t.get("parameters") or {}).get("properties") or {})
            out["confirmations"][f"wire_schema_{t.get('name')}"] = sorted(props.keys())
else:
    out["wire_tool_names"] = None

# 2. durable events
dur_path = os.path.join(ART, "runtime-rwe-durable-events.json")
calls, results = [], []
if os.path.exists(dur_path):
    for row in json.load(open(dur_path)):
        if row.get("type") == "tool/call": calls.append(row)
        elif row.get("type") == "tool/result": results.append(row)
out["tool_call_count"] = len(calls)
out["tool_result_count"] = len(results)
out["tool_names_called"] = sorted({c.get("name") for c in calls if c.get("name")})
for r in results:
    cid = r.get("callId")
    meta = r.get("meta")
    is_err = r.get("isError")
    content = r.get("content")
    text = ""
    if isinstance(content, list):
        text = " ".join(str(part.get("text", "")) for part in content if isinstance(part, dict))
    out.setdefault("result_details", []).append({
        "callId": cid, "isError": is_err,
        "meta_keys": sorted(meta.keys()) if isinstance(meta, dict) else meta,
        "text_head": text[:200],
    })

# 3. probe file effect
events_path = os.path.join(ART, "runtime-events.jsonl")
if os.path.exists(events_path):
    evs = [json.loads(l) for l in open(events_path) if l.strip()]
    for e in evs:
        if e.get("kind") == "probe-complete":
            out["probe_complete"] = e.get("data")
        if e.get("kind") in ("launch", "ready"):
            out.setdefault("timeline", {})[e["kind"]] = e.get("t")

with open(os.path.join(ART, "runtime-analysis.json"), "w") as f:
    json.dump(out, f, indent=2)
print(json.dumps({k: out.get(k) for k in ("wire_tool_names", "tool_names_called", "tool_call_count", "confirmations")}, indent=1)[:1500])
