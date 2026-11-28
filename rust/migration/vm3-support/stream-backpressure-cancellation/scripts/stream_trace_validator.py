#!/usr/bin/env python3
"""Validate ordered stream/backpressure/cancellation traces.

Input is JSON Lines. This validator is transport-neutral: native tests or an
instrumented harness emit events, while this script checks ordering, queue,
cancellation, reconnect-generation, terminal, and shutdown invariants without
building the Rust workspace.

Required event fields: `time_ms` (number) and `event` (string). Stream events
also use `stream` (string). Optional generation is a nonnegative integer.

Recognized events:
  open, produce, enqueue_write, write_complete, cancel_requested,
  cancel_propagated, source_cleanup, terminal, reconnect, shutdown_started,
  shutdown_complete

Queue accounting uses enqueue_write/write_complete `bytes`. The writer is a
single FIFO: write completions must complete in enqueue order.
"""

from __future__ import annotations

import argparse
import json
import sys
from collections import deque
from pathlib import Path
from typing import Any

TERMINAL_KINDS = {"end", "error", "cancelled"}


def load_events(path: Path) -> list[dict[str, Any]]:
    events: list[dict[str, Any]] = []
    with path.open("r", encoding="utf-8") as handle:
        for line_number, line in enumerate(handle, 1):
            if not line.strip() or line.lstrip().startswith("#"):
                continue
            try:
                event = json.loads(line)
            except json.JSONDecodeError as error:
                raise ValueError(f"{path}:{line_number}: invalid JSON: {error}") from error
            if not isinstance(event, dict):
                raise ValueError(f"{path}:{line_number}: event must be an object")
            if not isinstance(event.get("time_ms"), (int, float)):
                raise ValueError(f"{path}:{line_number}: numeric time_ms is required")
            if not isinstance(event.get("event"), str):
                raise ValueError(f"{path}:{line_number}: string event is required")
            event["_line"] = line_number
            events.append(event)
    return events


def validate(
    events: list[dict[str, Any]],
    *,
    max_cancel_ms: float,
    max_shutdown_ms: float,
    queue_limit_bytes: int,
    queue_overshoot_bytes: int,
) -> list[str]:
    violations: list[str] = []
    opened: set[str] = set()
    terminal: set[str] = set()
    last_sequence: dict[str, int] = {}
    generation: dict[str, int] = {}
    cancel_requested: dict[str, float] = {}
    cancel_propagated: dict[str, float] = {}
    shutdown_started: float | None = None
    writer_fifo: deque[tuple[str, int, int, int]] = deque()
    queued_bytes = 0
    high_water = 0

    def at(event: dict[str, Any]) -> str:
        return f"line {event['_line']} ({event['event']})"

    def stream_of(event: dict[str, Any]) -> str | None:
        stream = event.get("stream")
        if stream is not None and not isinstance(stream, str):
            violations.append(f"{at(event)}: stream must be a string")
            return None
        return stream

    def check_generation(event: dict[str, Any], stream: str) -> None:
        value = event.get("generation")
        if value is None:
            return
        if not isinstance(value, int) or value < 0:
            violations.append(f"{at(event)}: generation must be a nonnegative integer")
            return
        current = generation.get(stream, 0)
        if value < current:
            violations.append(
                f"{at(event)}: stale generation {value} for {stream}; current generation is {current}"
            )
        else:
            generation[stream] = value

    for event in events:
        kind = event["event"]
        stream = stream_of(event)
        if stream is not None:
            check_generation(event, stream)

        if kind == "open":
            if stream is None:
                violations.append(f"{at(event)}: open requires stream")
            elif stream in terminal:
                violations.append(f"{at(event)}: stream id reused after terminal frame")
            else:
                opened.add(stream)
                generation.setdefault(stream, int(event.get("generation", 0) or 0))
            continue

        if kind == "reconnect":
            if stream is not None:
                generation[stream] = max(generation.get(stream, 0), int(event.get("generation", 0) or 0))
            continue

        if kind == "shutdown_started":
            shutdown_started = float(event["time_ms"])
            continue

        if kind == "shutdown_complete":
            if shutdown_started is None:
                violations.append(f"{at(event)}: shutdown_complete without shutdown_started")
            elif float(event["time_ms"]) - shutdown_started > max_shutdown_ms:
                violations.append(
                    f"{at(event)}: shutdown cleanup exceeded {max_shutdown_ms} ms"
                )
            continue

        if stream is None:
            violations.append(f"{at(event)}: {kind} requires stream")
            continue
        if stream not in opened and kind not in {"cancel_requested"}:
            violations.append(f"{at(event)}: {kind} before open for {stream}")
        if stream in terminal and kind in {"produce", "enqueue_write", "terminal"}:
            violations.append(f"{at(event)}: {kind} after terminal for {stream}")

        if kind in {"produce", "enqueue_write", "write_complete"}:
            sequence = event.get("seq")
            if not isinstance(sequence, int) or sequence < 1:
                violations.append(f"{at(event)}: {kind} requires positive integer seq")
            else:
                previous = last_sequence.get(stream, 0)
                if kind == "produce":
                    if sequence <= previous:
                        violations.append(
                            f"{at(event)}: non-monotone produce seq {sequence} after {previous} for {stream}"
                        )
                    last_sequence[stream] = sequence

        if kind == "enqueue_write":
            byte_count = event.get("bytes")
            sequence = event.get("seq")
            if not isinstance(byte_count, int) or byte_count < 0:
                violations.append(f"{at(event)}: enqueue_write requires nonnegative integer bytes")
                byte_count = 0
            if isinstance(sequence, int):
                writer_fifo.append((stream, sequence, byte_count, int(event["_line"])))
                queued_bytes += byte_count
                high_water = max(high_water, queued_bytes)

        elif kind == "produce":
            pass

        elif kind == "write_complete":
            sequence = event.get("seq")
            if not writer_fifo:
                violations.append(f"{at(event)}: write completion with empty writer FIFO")
            elif isinstance(sequence, int):
                expected = writer_fifo[0]
                actual = (stream, sequence)
                if expected[:2] != actual:
                    violations.append(
                        f"{at(event)}: writer FIFO violation; expected {expected[0]} seq {expected[1]} "
                        f"from line {expected[3]}, got {stream} seq {sequence}"
                    )
                    matched = False
                    for index, queued in enumerate(writer_fifo):
                        if queued[:2] == actual:
                            byte_count = queued[2]
                            del writer_fifo[index]
                            queued_bytes -= byte_count
                            matched = True
                            break
                    if not matched:
                        byte_count = 0
                else:
                    _, _, byte_count, _ = writer_fifo.popleft()
                    queued_bytes -= byte_count

        elif kind == "cancel_requested":
            cancel_requested[stream] = float(event["time_ms"])

        elif kind == "cancel_propagated":
            cancel_propagated[stream] = float(event["time_ms"])

        elif kind == "source_cleanup":
            started = cancel_requested.get(stream)
            if started is not None and float(event["time_ms"]) - started > max_cancel_ms:
                violations.append(
                    f"{at(event)}: cancellation cleanup for {stream} exceeded {max_cancel_ms} ms"
                )
            if stream not in cancel_propagated and started is not None:
                violations.append(f"{at(event)}: source_cleanup before cancel_propagated for {stream}")

        elif kind == "terminal":
            terminal_kind = event.get("kind", "end")
            if terminal_kind not in TERMINAL_KINDS:
                violations.append(f"{at(event)}: unknown terminal kind {terminal_kind!r}")
            if stream in terminal:
                violations.append(f"{at(event)}: duplicate terminal frame for {stream}")
            terminal.add(stream)

        else:
            violations.append(f"{at(event)}: unknown event kind")

    if writer_fifo:
        violations.append(f"end of trace: {len(writer_fifo)} write(s) never completed")
    if high_water > queue_limit_bytes + queue_overshoot_bytes:
        violations.append(
            f"queue high-water {high_water} bytes exceeded limit {queue_limit_bytes} plus allowed overshoot {queue_overshoot_bytes}"
        )
    return violations


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path, help="JSONL trace to validate")
    parser.add_argument("--max-cancel-ms", type=float, default=100.0)
    parser.add_argument("--max-shutdown-ms", type=float, default=5_000.0)
    parser.add_argument("--queue-limit-bytes", type=int, default=1_048_576)
    parser.add_argument("--queue-overshoot-bytes", type=int, default=0)
    parser.add_argument("--json", action="store_true", help="emit machine-readable report")
    args = parser.parse_args(argv)

    try:
        events = load_events(args.trace)
        violations = validate(
            events,
            max_cancel_ms=args.max_cancel_ms,
            max_shutdown_ms=args.max_shutdown_ms,
            queue_limit_bytes=args.queue_limit_bytes,
            queue_overshoot_bytes=args.queue_overshoot_bytes,
        )
    except ValueError as error:
        violations = [str(error)]
        events = []

    report = {
        "trace": str(args.trace),
        "events": len(events),
        "valid": not violations,
        "violations": violations,
    }
    if args.json:
        print(json.dumps(report, indent=2, sort_keys=True))
    else:
        if violations:
            print(f"INVALID: {args.trace}")
            for violation in violations:
                print(f"- {violation}")
        else:
            print(f"VALID: {args.trace} ({len(events)} events)")
    return 1 if violations else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
