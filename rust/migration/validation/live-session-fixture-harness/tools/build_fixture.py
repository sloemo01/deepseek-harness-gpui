#!/usr/bin/env python3
"""Deterministic fixture generator: oracle recorded session -> timed v4 fixture.

Why this exists (confirmed normalization gap): committed oracle snapshot
sessions under `snapshots/session/*/session.v4.jsonl` are normalization fixed
points — envelope `seq`/`time` are stripped and volatile identities are typed
tokens (`{{session:1}}`, `{{message:2}}`, ...). They therefore CANNOT drive
elapsed-time, StatsPills, memory, or screenshot acceptance as committed:
`sessionStats` needs envelope times for every wall-clock figure and stream
record times for first-token/decode figures. This generator re-injects a
documented deterministic timing lattice and resolves normalization tokens to
fixed values, so the result is byte-for-byte reproducible and fully keyless.

Timing lattice (all ms, monotonic by construction):
- T0 = 1725000000000 (fixed epoch, matching the wave-8 persistence golden)
- turn/start:      cursor += 100
- step/start:      cursor += 20   (records the step boundary time)
- assistant/message: cursor = max(cursor + 1, step_start + 1200)  -> 1200ms model wall
- tool/call:       cursor += 5    (records the dispatch time)
- tool/result:     cursor = max(cursor + 1, call_time + 420)      -> 420ms tool wall
- step/end:        cursor += 5
- turn/end:        cursor += 10
- job/registered, job/settled: cursor += 2; embedded startedAt/finishedAt are
  rewritten to the envelope time so transcript elapsed displays stay consistent
- every other event: cursor += 1

Stream rewriting inside each assistant/message uses a piecewise-linear
two-segment map anchored on the semantically meaningful endpoints: the
stream's first-token time lands exactly at step_start + STREAM_TTFT_MS and
the stream's last time lands exactly at message_time - STREAM_TAIL_MS. Times
at or before the first token scale uniformly from the original
[earliest, first-token] segment into [step_start + STREAM_LEAD_MS,
step_start + STREAM_TTFT_MS]; later times scale uniformly into the decode
window. This keeps ttft and decode wall realistic and non-degenerate
regardless of how the oracle recording distributed its raw capture times,
while preserving intra-stream ordering and relative spacing inside each
segment. Streams without any token time fall back to a single-segment map of
their whole span into the same outer window. Degenerate zero-span segments
collapse onto their target endpoint.

Usage: build_fixture.py <oracle-session.v4.jsonl> <out-fixture.jsonl> [--report <report.json>]
"""

import json
import os
import re
import sys

T0 = 1725000000000
LATTICE = {
    "turn/start": 100,
    "step/start": 20,
    "tool/call": 5,
    "step/end": 5,
    "turn/end": 10,
    "job/registered": 2,
    "job/settled": 2,
}
MODEL_WALL_MS = 1200
TOOL_WALL_MS = 420
STREAM_LEAD_MS = 40
STREAM_TTFT_MS = 350
STREAM_TAIL_MS = 5

TOKEN_RE = re.compile(r"\{\{([^}:]+)(?::(\d+))?\}\}")


def resolve_tokens(value, counter):
    """Recursively replace normalization tokens with deterministic fixed values."""
    if isinstance(value, str):
        def repl(match):
            name, ordinal = match.group(1), match.group(2)
            key = f"{name}:{ordinal or ''}"
            if key not in counter:
                counter[key] = len(counter) + 1
            slug = f"fixture-{name}-{counter[key]:04d}"
            return slug
        return TOKEN_RE.sub(repl, value)
    if isinstance(value, list):
        return [resolve_tokens(item, counter) for item in value]
    if isinstance(value, dict):
        return {key: resolve_tokens(item, counter) for key, item in value.items()}
    return value


def record_time_span(stream):
    """Earliest and latest time visible in one compact stream, or None."""
    times = []

    def add_run(run):
        time = run.get("time0")
        if not isinstance(time, int):
            return
        fragments = run.get("args") if run.get("type") == "tool-call-chunks" else run.get("texts")
        count = len(fragments or [])
        dt = run.get("dt") or []
        times.append(time)
        cursor = time
        for index in range(1, count):
            cursor += dt[index - 1] if index - 1 < len(dt) else 0
        if count > 1:
            times.append(cursor)

    for record in stream:
        if not isinstance(record, dict):
            continue
        if record.get("type") == "chunk":
            if isinstance(record.get("time"), int):
                times.append(record["time"])
        elif record.get("type") in ("text-chunks", "reasoning-chunks", "tool-call-chunks"):
            add_run(record)
    if not times:
        return None
    return min(times), max(times)


def scale_shift_stream(stream, src_lo, src_hi, dst_lo, dst_hi, src_anchor=None, dst_anchor=None):
    """Piecewise-linear re-anchoring of every time inside the stream records.

    With both anchors, times at or below src_anchor map linearly from
    [src_lo, src_anchor] onto [dst_lo, dst_anchor] and later times from
    [src_anchor, src_hi] onto [dst_anchor, dst_hi]; zero-span segments
    collapse onto their target endpoint. Without anchors the whole span maps
    linearly onto [dst_lo, dst_hi]."""
    src_span = src_hi - src_lo
    dst_span = dst_hi - dst_lo

    def map_time(value):
        if not isinstance(value, int):
            return value
        if src_anchor is None or dst_anchor is None:
            if src_span == 0:
                return (dst_lo + dst_hi) // 2
            return dst_lo + round((value - src_lo) * dst_span / src_span)
        if value <= src_anchor:
            if src_anchor == src_lo:
                return dst_anchor
            return dst_lo + round((value - src_lo) * (dst_anchor - dst_lo) / (src_anchor - src_lo))
        if src_hi == src_anchor:
            return dst_anchor
        return dst_anchor + round((value - src_anchor) * (dst_hi - dst_anchor) / (src_hi - src_anchor))

    out = []
    for record in stream:
        if not isinstance(record, dict):
            out.append(record)
            continue
        record = dict(record)
        if record.get("type") == "chunk":
            record["time"] = map_time(record.get("time"))
        elif record.get("type") in ("text-chunks", "reasoning-chunks", "tool-call-chunks"):
            fragments = record.get("args") if record.get("type") == "tool-call-chunks" else record.get("texts")
            count = len(fragments or [])
            dt = record.get("dt") or []
            if isinstance(record.get("time0"), int) and count:
                source_times = [record["time0"]]
                for index in range(1, count):
                    source_times.append(source_times[-1] + (dt[index - 1] if index - 1 < len(dt) else 0))
                mapped = [map_time(value) for value in source_times]
                record["time0"] = mapped[0]
                if isinstance(record.get("dt"), list):
                    record["dt"] = [max(0, mapped[index + 1] - mapped[index]) for index in range(len(mapped) - 1)]
        out.append(record)
    return out


def build(oracle_path, fixture_path, report_path=None):
    lines = open(oracle_path).read().splitlines()
    counter = {}
    raw = [json.loads(line) for line in lines]
    header, events = raw[0], raw[1:]
    header = resolve_tokens(header, counter)

    cursor = T0
    step_starts = {}
    call_times = {}
    out_events = []
    for seq, event in enumerate(events):
        event = resolve_tokens(event, counter)
        kind = event.get("type")
        data = event.get("data") or {}
        increment = LATTICE.get(kind, 1)
        if kind == "assistant/message":
            key = (data.get("turn"), data.get("step"))
            start = step_starts.get(key)
            target = (start + MODEL_WALL_MS) if start is not None else cursor + increment
            cursor = max(cursor + 1, target)
        elif kind == "tool/result":
            source = ((data.get("message") or {}).get("source") or {})
            dispatched = call_times.get(source.get("callId"))
            target = (dispatched + TOOL_WALL_MS) if dispatched is not None else cursor + increment
            cursor = max(cursor + 1, target)
        else:
            cursor += increment
        time = cursor
        if kind == "step/start":
            step_starts[(data.get("turn"), data.get("step"))] = time
        if kind == "tool/call":
            call_times[data.get("callId")] = time
        if kind == "job/registered" and isinstance(data.get("startedAt"), int):
            data["startedAt"] = time
        if kind == "job/settled" and isinstance(data.get("finishedAt"), int):
            data["finishedAt"] = time
        if kind in ("assistant/message", "assistant/attempt") and isinstance(data.get("stream"), list):
            key = (data.get("turn"), data.get("step"))
            start = step_starts.get(key)
            if start is not None:
                span = record_time_span(data["stream"])
                if span is not None:
                    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
                    from fixture_folds import stream_first_token_time
                    src_anchor = stream_first_token_time(data["stream"])
                    dst_anchor = start + STREAM_TTFT_MS if src_anchor is not None else None
                    dst_lo = start + STREAM_LEAD_MS
                    dst_hi = max(dst_lo, time - STREAM_TAIL_MS)
                    if dst_anchor is not None and dst_anchor >= dst_hi:
                        dst_hi = dst_anchor
                    data["stream"] = scale_shift_stream(
                        data["stream"], span[0], span[1], dst_lo, dst_hi,
                        src_anchor=src_anchor, dst_anchor=dst_anchor)
        record = {"type": kind, "seq": seq, "time": time, "data": data}
        for optional in ("surfaceOp", "sourceEventSeqs", "ignorable"):
            if optional in event:
                record[optional] = event[optional]
        out_events.append(record)

    with open(fixture_path, "w") as handle:
        handle.write(json.dumps(header, separators=(",", ":")) + "\n")
        for record in out_events:
            handle.write(json.dumps(record, separators=(",", ":")) + "\n")

    report = {
        "oracle": oracle_path,
        "fixture": fixture_path,
        "lattice": {
            "t0": T0, "increments": LATTICE, "modelWallMs": MODEL_WALL_MS,
            "toolWallMs": TOOL_WALL_MS, "streamLeadMs": STREAM_LEAD_MS,
            "streamTtftMs": STREAM_TTFT_MS, "streamTailMs": STREAM_TAIL_MS,
        },
        "events": len(out_events),
        "resolvedTokens": counter,
        "stepsTimed": len(step_starts),
        "toolCallsTimed": len(call_times),
    }
    if report_path:
        with open(report_path, "w") as handle:
            json.dump(report, handle, indent=2)
    return report


def main(argv):
    if len(argv) < 3:
        print(__doc__)
        return 2
    report_path = None
    if "--report" in argv:
        report_path = argv[argv.index("--report") + 1]
    report = build(argv[1], argv[2], report_path)
    print(json.dumps({"events": report["events"], "stepsTimed": report["stepsTimed"],
                      "toolCallsTimed": report["toolCallsTimed"]}))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
