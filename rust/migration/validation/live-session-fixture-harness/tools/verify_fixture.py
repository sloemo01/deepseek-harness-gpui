#!/usr/bin/env python3
"""Keyless, cargo-independent fixture acceptance verifier.

Reads a timed v4 fixture JSONL produced by build_fixture.py, folds it through
the mechanical ports in fixture_folds.py, derives the transcript digest,
per-step elapsed readings, StatsPills inputs (sessionStats + tokenUsage wire
views plus cache-hit/decode display figures), and compares everything against
the committed expected.json. Emits a machine-readable verdict on stdout and
exits nonzero on any mismatch.

Usage: verify_fixture.py <fixture.jsonl> <expected.json> [--out <verdict.json>]
"""

import hashlib
import json
import sys

from fixture_folds import (
    session_stats_init, session_stats_apply, session_stats_view,
    token_usage_init, token_usage_apply, token_usage_view,
    stream_first_token_time,
)


def load_fixture(path):
    lines = open(path).read().splitlines()
    header = json.loads(lines[0])
    events = [json.loads(line) for line in lines[1:]]
    return header, events


def fold_events(events):
    stats = session_stats_init()
    usage = token_usage_init()
    monotonic = True
    sequenced = True
    previous_time = None
    for index, event in enumerate(events):
        kind = event.get("type")
        time = event.get("time")
        data = event.get("data") or {}
        if event.get("seq") != index:
            sequenced = False
        if previous_time is not None and isinstance(time, int) and time < previous_time:
            monotonic = False
        if isinstance(time, int):
            previous_time = time
        stats = session_stats_apply(stats, kind, time, data)
        usage = token_usage_apply(usage, kind, data)
    return stats, usage, monotonic, sequenced


def transcript_digest(events):
    """Ordered transcript rows sufficient for transcript acceptance: user and
    system messages, assembled assistant content kinds, tool calls with names,
    tool results with error flags, and step/turn boundaries."""
    rows = []
    for event in events:
        kind = event.get("type")
        data = event.get("data") or {}
        if kind in ("user/message", "system/message", "developer/message"):
            message = data.get("message") or data
            content = message.get("content")
            text = content if isinstance(content, str) else json.dumps(content, sort_keys=True)
            rows.append({
                "row": kind.split("/")[0],
                "turn": data.get("turn"),
                "sha256": hashlib.sha256(text.encode()).hexdigest()[:16],
                "chars": len(text),
            })
        elif kind == "assistant/message":
            message = data.get("message") or {}
            parts = []
            for block in message.get("content") or []:
                if isinstance(block, dict):
                    parts.append(block.get("type"))
            rows.append({
                "row": "assistant",
                "turn": data.get("turn"),
                "step": data.get("step"),
                "blocks": parts,
                "firstTokenTime": stream_first_token_time(data.get("stream")),
                "outputTokens": (data.get("usage") or {}).get("outputTokens"),
            })
        elif kind == "tool/call":
            rows.append({
                "row": "tool-call",
                "turn": data.get("turn"),
                "step": data.get("step"),
                "name": data.get("name"),
                "callId": data.get("callId"),
            })
        elif kind == "tool/result":
            message = data.get("message") or {}
            rows.append({
                "row": "tool-result",
                "turn": data.get("turn"),
                "step": data.get("step"),
                "isError": bool(message.get("isError")),
                "time": event.get("time"),
            })
        elif kind in ("step/start", "step/end", "turn/start", "turn/end"):
            rows.append({"row": kind, "turn": data.get("turn"), "step": data.get("step"),
                         "time": event.get("time")})
    return rows


def elapsed_readings(events):
    """Per-step and per-turn wall-clock readings for elapsed-time acceptance."""
    step_starts = {}
    step_rows = []
    turn_starts = {}
    turn_rows = []
    for event in events:
        kind = event.get("type")
        data = event.get("data") or {}
        time = event.get("time")
        key = (data.get("turn"), data.get("step"))
        if kind == "step/start":
            step_starts[key] = time
        elif kind == "assistant/message" and key in step_starts:
            step_rows.append({
                "turn": key[0], "step": key[1],
                "llmMs": max(0, time - step_starts[key]),
                "firstTokenTime": stream_first_token_time(data.get("stream")),
                "startTime": step_starts[key],
                "messageTime": time,
            })
        elif kind == "turn/start":
            turn_starts[data.get("turn")] = time
        elif kind == "turn/end":
            start = turn_starts.get(data.get("turn"))
            if start is not None:
                turn_rows.append({"turn": data.get("turn"), "wallMs": max(0, time - start)})
    return {"steps": step_rows, "turns": turn_rows}


def stats_pills_reading(stats_view, usage_view):
    """Display-level inputs the StatsPills unit consumes (u115a): totals plus
    the derived cache-hit percent and decode tokens-per-second figures."""
    prompt_side = (usage_view["uncachedInputTokens"] + usage_view["cacheReadTokens"]
                   + usage_view["cacheWriteTokens"])
    cache_hit_percent = None
    if prompt_side > 0:
        cache_hit_percent = round(usage_view["cacheReadTokens"] * 1000 / prompt_side) / 10
    tokens_per_second = None
    if stats_view["decodeMs"] > 0:
        tokens_per_second = round(stats_view["decodeTokens"] * 1000 / stats_view["decodeMs"])
    ttft_average = None
    if stats_view["ttftSteps"] > 0:
        ttft_average = round(stats_view["ttftMs"] / stats_view["ttftSteps"])
    return {
        "sessionStats": stats_view,
        "tokenUsage": usage_view,
        "promptSideTokens": prompt_side,
        "cacheHitPercent": cache_hit_percent,
        "decodeTokensPerSecond": tokens_per_second,
        "ttftAverageMs": ttft_average,
    }


def verify(fixture_path, expected_path, out_path=None):
    header, events = load_fixture(fixture_path)
    stats, usage, monotonic, sequenced = fold_events(events)
    actual = {
        "header": {"version": header.get("version"), "type": header.get("type")},
        "eventCount": len(events),
        "monotonicEnvelopeTimes": monotonic,
        "contiguousSeqs": sequenced,
        "sessionStats": session_stats_view(stats),
        "tokenUsage": token_usage_view(usage),
        "statsPills": stats_pills_reading(session_stats_view(stats), token_usage_view(usage)),
        "elapsed": elapsed_readings(events),
        "transcript": transcript_digest(events),
    }
    expected = json.load(open(expected_path))
    mismatches = []

    def compare(path, actual_value, expected_value):
        if actual_value != expected_value:
            mismatches.append({"path": path, "expected": expected_value, "actual": actual_value})

    compare("eventCount", actual["eventCount"], expected.get("eventCount"))
    compare("monotonicEnvelopeTimes", actual["monotonicEnvelopeTimes"], True)
    compare("contiguousSeqs", actual["contiguousSeqs"], True)
    compare("sessionStats", actual["sessionStats"], expected.get("sessionStats"))
    compare("tokenUsage", actual["tokenUsage"], expected.get("tokenUsage"))
    compare("statsPills", actual["statsPills"], expected.get("statsPills"))
    compare("elapsed", actual["elapsed"], expected.get("elapsed"))
    compare("transcript", actual["transcript"], expected.get("transcript"))

    verdict = {
        "fixture": fixture_path,
        "expected": expected_path,
        "status": "pass" if not mismatches else "fail",
        "mismatches": mismatches,
        "actual": actual,
    }
    if out_path:
        with open(out_path, "w") as handle:
            json.dump(verdict, handle, indent=2)
    print(json.dumps({"status": verdict["status"], "mismatches": len(mismatches),
                      "sessionStats": actual["sessionStats"],
                      "statsPills": {k: actual["statsPills"][k] for k in
                                     ("cacheHitPercent", "decodeTokensPerSecond", "ttftAverageMs")}}))
    return 0 if not mismatches else 1


def main(argv):
    if len(argv) < 3:
        print(__doc__)
        return 2
    out_path = None
    if "--out" in argv:
        out_path = argv[argv.index("--out") + 1]
    return verify(argv[1], argv[2], out_path)


if __name__ == "__main__":
    sys.exit(main(sys.argv))
