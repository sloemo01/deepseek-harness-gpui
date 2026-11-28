#!/usr/bin/env python3
"""Generate deterministic, public synthetic OOM/memory benchmark fixtures.

The output is an implementation-neutral stimulus bundle. Native implementation owners
must translate these operations through production APIs; these files are not a DSH
session-log format and must not be loaded as one.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import random
import shutil
import sys
from pathlib import Path
from typing import Any, BinaryIO

GENERATOR_SCHEMA = "dsh-oom-fixture/v1"
DEFAULT_SEED = 873421

SCALES: dict[str, dict[str, Any]] = {
    "quick": {
        "events": 1000,
        "idle_sessions": 2,
        "mock_requests": 10,
        "corpus_sessions": 10,
        "corpus_mib": 1,
        "compaction_rounds": 2,
        "images": 2,
        "attachment_mib": 1,
        "stream_mib": 1,
        "large_tool_output_bytes": 16 * 1024,
    },
    "qualification": {
        "events": 250000,
        "idle_sessions": 50,
        "mock_requests": 500,
        "corpus_sessions": 1000,
        "corpus_mib": 1024,
        "compaction_rounds": 20,
        "images": 24,
        "attachment_mib": 4,
        "stream_mib": 100,
        "large_tool_output_bytes": 4 * 1024 * 1024,
    },
}

SCENARIOS = {
    "long-session-soak",
    "cold-corpus-rebuild",
    "gpui-transcript-media",
    "stream-backpressure",
    "process-shutdown-recovery",
    "compaction-cancel-resume",
    "spill-terminal-attachments",
    "idle-pressure-observability",
}


class PayloadWriter:
    def __init__(self, handle: BinaryIO):
        self.handle = handle
        self.offset = 0
        self.sha256 = hashlib.sha256()

    def write(self, data: bytes) -> dict[str, Any]:
        start = self.offset
        self.handle.write(data)
        self.sha256.update(data)
        self.offset += len(data)
        return {"payload_offset": start, "payload_bytes": len(data), "payload_sha256": hashlib.sha256(data).hexdigest()}


def deterministic_bytes(rng: random.Random, size: int) -> bytes:
    # random.randbytes is deterministic for a fixed seed and avoids storing prompt- or
    # user-like material. Qualification generation is intentionally offline rather than
    # done inside a timed endpoint.
    return rng.randbytes(size)


def deterministic_text(seed: int, tag: str, size: int) -> bytes:
    pieces: list[str] = []
    total = 0
    counter = 0
    while total < size:
        token = hashlib.sha256(f"{seed}:{tag}:{counter}".encode("ascii")).hexdigest()[:12]
        piece = f"{token} synthetic{counter} "
        pieces.append(piece)
        total += len(piece)
        counter += 1
    return ("".join(pieces)[:size]).encode("utf-8")


def write_json(path: Path, value: Any) -> None:
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def write_events(path: Path, payload_path: Path, *, seed: int, events: int, attachments: int, attachment_bytes: int, compaction_rounds: int, large_tool_output_bytes: int) -> dict[str, int]:
    rng = random.Random(seed)
    facts = {"events": 0, "tool_outputs": 0, "attachment_refs": 0, "compaction_checkpoints": 0, "payload_bytes": 0}
    with path.open("w", encoding="utf-8", newline="\n") as events_out, payload_path.open("wb") as payload_out:
        payloads = PayloadWriter(payload_out)
        for seq in range(1, events + 1):
            turn = (seq - 1) // 25 + 1
            kind = seq % 25
            event: dict[str, Any] = {"seq": seq, "turn": turn}
            if kind == 1:
                event["type"] = "turn/start"
            elif kind == 2:
                size = 1024 + (seq % 3072)
                event.update({"type": "user/message", "mime": "text/plain", **payloads.write(deterministic_text(seed, f"user-{seq}", size))})
            elif 3 <= kind <= 12:
                size = 64 + (seq % 192)
                event.update({"type": "assistant/stream-delta", "block": "text" if seq % 2 else "reasoning", **payloads.write(deterministic_text(seed, f"delta-{seq}", size))})
            elif kind == 13:
                event.update({"type": "tool/call", "tool": "synthetic_tool", "arguments_bytes": 256})
            elif 14 <= kind <= 16:
                large = seq % 5000 == 14
                size = large_tool_output_bytes if large else 4096 + (seq % 8192)
                event.update({"type": "tool/result", "tool": "synthetic_tool", "large": large, **payloads.write(deterministic_bytes(rng, size))})
                facts["tool_outputs"] += 1
            elif kind == 17 and attachments:
                attachment = (seq // 25) % attachments
                event.update({"type": "attachment/ref", "attachment": f"att-{attachment:03d}.bin", "bytes": attachment_bytes})
                facts["attachment_refs"] += 1
            elif kind == 18 and compaction_rounds and turn % max(1, (events // 25) // compaction_rounds) == 0:
                event.update({"type": "compaction/checkpoint", "checkpoint": turn, "model_visible_prefix_exact": True})
                facts["compaction_checkpoints"] += 1
            elif kind == 24:
                event["type"] = "turn/end"
            else:
                event.update({"type": "assistant/stream-delta", "block": "text", **payloads.write(deterministic_text(seed, f"other-{seq}", 96))})
            events_out.write(json.dumps(event, separators=(",", ":"), sort_keys=True) + "\n")
            facts["events"] += 1
        facts["payload_bytes"] = payloads.offset
    return facts


def write_corpus(root: Path, *, seed: int, sessions: int, mib: int) -> dict[str, int]:
    rng = random.Random(seed + 1)
    catalog_path = root / "catalog.jsonl"
    payload_path = root / "corpus-payloads.bin"
    total_bytes = mib * 1024 * 1024
    per_session = max(1, total_bytes // sessions)
    facts = {"sessions": sessions, "decoded_bytes": 0}
    with catalog_path.open("w", encoding="utf-8", newline="\n") as catalog, payload_path.open("wb") as payload_out:
        payloads = PayloadWriter(payload_out)
        for rank in range(sessions):
            size = per_session if rank < sessions - 1 else max(1, total_bytes - payloads.offset)
            ref = payloads.write(deterministic_bytes(rng, size))
            row = {"rank": rank, "session": f"synthetic-corpus-{rank:05d}", "decoded": True, **ref}
            if rank == sessions - 1:
                row["inject_corrupt_record"] = True
            if rank == sessions - 2:
                row["inject_oversized_frame"] = True
            catalog.write(json.dumps(row, separators=(",", ":"), sort_keys=True) + "\n")
        facts["decoded_bytes"] = payloads.offset
    return facts


def write_attachments(root: Path, *, seed: int, count: int, mib_each: int) -> None:
    attachment_dir = root / "attachments"
    attachment_dir.mkdir(exist_ok=True)
    rng = random.Random(seed + 2)
    for index in range(count):
        (attachment_dir / f"att-{index:03d}.bin").write_bytes(deterministic_bytes(rng, mib_each * 1024 * 1024))


def generate(args: argparse.Namespace) -> dict[str, Any]:
    scale = SCALES[args.scale]
    root = args.output
    if root.exists():
        shutil.rmtree(root)
    root.mkdir(parents=True)

    events = int(scale["events"])
    compaction_rounds = int(scale["compaction_rounds"])
    if args.scenario == "gpui-transcript-media":
        attachments = int(scale["images"])
    elif args.scenario == "spill-terminal-attachments":
        attachments = 12
    elif args.scenario in {"long-session-soak", "compaction-cancel-resume"}:
        attachments = max(1, int(scale["images"]) // 4)
    else:
        attachments = 0
    attachment_mib = int(scale["attachment_mib"])
    if attachments:
        write_attachments(root, seed=args.seed, count=attachments, mib_each=attachment_mib)

    event_facts: dict[str, int] = {}
    corpus_facts: dict[str, int] = {}
    if args.scenario in {"long-session-soak", "gpui-transcript-media", "compaction-cancel-resume", "spill-terminal-attachments"}:
        rounds = compaction_rounds if args.scenario in {"long-session-soak", "compaction-cancel-resume"} else 0
        event_facts = write_events(
            root / "events.jsonl",
            root / "event-payloads.bin",
            seed=args.seed,
            events=events,
            attachments=attachments,
            attachment_bytes=attachment_mib * 1024 * 1024,
            compaction_rounds=rounds,
            large_tool_output_bytes=int(scale["large_tool_output_bytes"]),
        )
    if args.scenario == "cold-corpus-rebuild":
        corpus_facts = write_corpus(root, seed=args.seed, sessions=int(scale["corpus_sessions"]), mib=int(scale["corpus_mib"]))

    workload = {
        "schema": GENERATOR_SCHEMA,
        "scenario": args.scenario,
        "scale": args.scale,
        "seed": args.seed,
        "note": "Implementation-neutral stimulus; adapters must execute production APIs and must not treat this as a DSH session log.",
        "inputs": {
            "events": events,
            "watermark_events": events // 2,
            "idle_sessions": int(scale["idle_sessions"]),
            "mock_requests": int(scale["mock_requests"]),
            "corpus_sessions": int(scale["corpus_sessions"]),
            "corpus_mib": int(scale["corpus_mib"]),
            "compaction_rounds": compaction_rounds,
            "stream_rate_mib_per_s": 10,
            "stream_mib": int(scale["stream_mib"]),
            "attachments": attachments,
            "attachment_mib_each": attachment_mib if attachments else 0,
            "open_close_cycles": 20,
            "process_types": ["shell", "pty", "lsp", "mcp", "native-worker"],
        },
        "facts": {"events": event_facts, "corpus": corpus_facts},
    }
    write_json(root / "workload.json", workload)
    stream_plan = {
        "rate_mib_per_s": 10,
        "total_mib": int(scale["stream_mib"]),
        "peers": {"slow": {"reads": False, "answers_heartbeats": True}, "healthy": {"reads": True}},
        "frame_cases": ["oversized", "empty", "keepalive-only", "transport-failure"],
        "cancel_after_mib": max(1, int(scale["stream_mib"]) // 2),
    }
    write_json(root / "stream-plan.json", stream_plan)
    faults = {
        "persistence": ["oversized-frame", "corrupt-record", "permanent-write-failure", "cache-invalidation"],
        "compaction": ["summary-timeout", "connection-reset", "operator-cancel", "checkpoint-write-failure"],
        "process": ["leader-exit", "term-ignoring-grandchild", "inherited-pipes", "failed-launch", "owner-crash"],
        "view": ["renderer-crash", "media-decode-failure", "hidden-terminal-overflow"],
    }
    write_json(root / "fault-injections.json", faults)

    files = []
    for path in sorted(item for item in root.rglob("*") if item.is_file() and item.name != "manifest.json"):
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        files.append({"path": str(path.relative_to(root)), "bytes": path.stat().st_size, "sha256": digest})
    manifest = {
        "schema": GENERATOR_SCHEMA,
        "scenario": args.scenario,
        "scale": args.scale,
        "seed": args.seed,
        "files": files,
    }
    write_json(root / "manifest.json", manifest)
    manifest["manifest_sha256"] = hashlib.sha256((root / "manifest.json").read_bytes()).hexdigest()
    return manifest


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scenario", required=True, choices=sorted(SCENARIOS))
    parser.add_argument("--scale", choices=sorted(SCALES), default="quick")
    parser.add_argument("--seed", type=int, default=DEFAULT_SEED)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args(argv)
    manifest = generate(args)
    print(json.dumps({"output": str(args.output), "manifest_sha256": manifest["manifest_sha256"], "files": len(manifest["files"])}, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
