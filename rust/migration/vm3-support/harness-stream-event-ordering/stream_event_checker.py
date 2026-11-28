#!/usr/bin/env python3
"""Standalone DeepSeek Harness assistant stream/event ordering checker.

Validates normalized JSON traces against the TypeScript oracle semantics for
process-local assistant frames, durable settlement ordering, retry isolation,
cancellation finalization, and reconnecting follow-stream baselines.

The checker is intentionally implementation-neutral: it consumes JSON only and
has no dependency on either repository or on compiled Rust/TypeScript code.
"""

from __future__ import annotations

import argparse
import json
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Iterable

SCHEMA = "dsh-stream-event-trace/v1"
SAFE_MIN = -(2**53 - 1)
SAFE_MAX = 2**53 - 1
SETTLEMENT_TYPES = {"assistant/message", "assistant/attempt"}


def is_int(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def safe_int(value: Any) -> bool:
    return is_int(value) and SAFE_MIN <= value <= SAFE_MAX


def nonneg_int(value: Any) -> bool:
    return safe_int(value) and value >= 0


def object_keys(value: dict[str, Any]) -> set[str]:
    return set(value.keys())


def exact_keys(value: dict[str, Any], keys: Iterable[str], label: str, path: str, errors: list[str]) -> bool:
    expected = set(keys)
    actual = object_keys(value)
    if actual != expected:
        missing = sorted(expected - actual)
        extra = sorted(actual - expected)
        parts = []
        if missing:
            parts.append("missing " + ",".join(missing))
        if extra:
            parts.append("extra " + ",".join(extra))
        errors.append(f"{path}: {label} keys mismatch ({'; '.join(parts)})")
        return False
    return True


def validate_run(record: dict[str, Any], members: int, label: str, path: str, errors: list[str]) -> tuple[bool, int, int, list[int]]:
    time0 = record.get("time0")
    index = record.get("index")
    dt = record.get("dt")
    ok = True
    if not safe_int(time0):
        errors.append(f"{path}: {label} time0 must be a safe integer")
        ok = False
        time0 = 0
    if not nonneg_int(index):
        errors.append(f"{path}: {label} index must be a non-negative safe integer")
        ok = False
        index = 0
    if not isinstance(dt, list) or any(not safe_int(item) for item in dt):
        errors.append(f"{path}: {label} dt must contain safe integers")
        ok = False
        dt = []
    if len(dt) != members - 1:
        errors.append(f"{path}: {label} dt length must be one less than its members")
        ok = False
    time = time0
    for gap in dt:
        if safe_int(gap):
            time += gap
            if not safe_int(time):
                errors.append(f"{path}: {label} member times must stay safe integers")
                ok = False
                break
    return ok, time0, index, dt


def expand_assistant_stream(stream: Any, path: str = "stream") -> tuple[list[dict[str, Any]], list[str]]:
    """Strictly validate and expand the TypeScript compact stream format.

    This mirrors packages/llm/llm/src/assistant-stream.ts validateRecord and
    expandAssistantStream, including exact-key and IEEE safe-integer checks.
    """
    errors: list[str] = []
    chunks: list[dict[str, Any]] = []
    if not isinstance(stream, list):
        return [], [f"{path}: assistant stream must be an array"]
    for record_index, record in enumerate(stream):
        rpath = f"{path}[{record_index}]"
        if not isinstance(record, dict):
            errors.append(f"{rpath}: assistant stream record must be an object")
            continue
        record_type = record.get("type")
        if record_type in {"text-chunks", "reasoning-chunks"}:
            exact_keys(record, ["type", "time0", "index", "dt", "texts"], record_type, rpath, errors)
            texts = record.get("texts")
            if not isinstance(texts, list) or any(not isinstance(item, str) for item in texts):
                errors.append(f"{rpath}: {record_type} texts must be a string array")
                continue
            if len(texts) == 0:
                errors.append(f"{rpath}: {record_type} texts must be non-empty")
                continue
            ok, time0, block_index, dt = validate_run(record, len(texts), record_type, rpath, errors)
            if not ok:
                continue
            time = time0
            for member_index, text in enumerate(texts):
                if member_index > 0:
                    time += dt[member_index - 1]
                chunk_type = "text-delta" if record_type == "text-chunks" else "reasoning-delta"
                chunks.append({"time": time, "chunk": {"type": chunk_type, "index": block_index, "text": text}})
        elif record_type == "tool-call-chunks":
            keys = ["type", "time0", "index", "dt", "id", "args"]
            if "name" in record:
                keys.insert(-1, "name")
            exact_keys(record, keys, record_type, rpath, errors)
            args = record.get("args")
            if not isinstance(args, list) or any(not isinstance(item, str) for item in args):
                errors.append(f"{rpath}: tool-call-chunks args must be a string array")
                continue
            if len(args) == 0:
                errors.append(f"{rpath}: tool-call-chunks args must be non-empty")
                continue
            tool_id = record.get("id")
            if not isinstance(tool_id, str) or tool_id == "":
                errors.append(f"{rpath}: tool-call-chunks id must be a non-empty string")
                continue
            name_present = "name" in record
            name = record.get("name")
            if name_present and (not isinstance(name, str) or name == ""):
                errors.append(f"{rpath}: tool-call-chunks name must be a non-empty string")
                continue
            ok, time0, block_index, dt = validate_run(record, len(args), record_type, rpath, errors)
            if not ok:
                continue
            time = time0
            for member_index, arguments_delta in enumerate(args):
                if member_index > 0:
                    time += dt[member_index - 1]
                chunk: dict[str, Any] = {
                    "type": "tool-call-delta",
                    "index": block_index,
                    "id": tool_id,
                    "argumentsDelta": arguments_delta,
                }
                if name_present:
                    chunk["name"] = name
                chunks.append({"time": time, "chunk": chunk})
        elif record_type == "chunk":
            exact_keys(record, ["type", "time", "chunk"], "chunk", rpath, errors)
            time = record.get("time")
            chunk = record.get("chunk")
            if not safe_int(time):
                errors.append(f"{rpath}: chunk time must be a safe integer")
                continue
            if not isinstance(chunk, dict):
                errors.append(f"{rpath}: assistant stream raw chunk must be a lossless JSON object")
                continue
            if not isinstance(chunk.get("type"), str):
                errors.append(f"{rpath}: assistant stream raw chunk type must be a string")
                continue
            chunks.append({"time": time, "chunk": chunk})
        else:
            errors.append(f"{rpath}: unsupported assistant stream record {record_type!r}")
    return chunks, errors


def validate_frame_shape(frame: Any, path: str, wire: bool = False) -> list[str]:
    errors: list[str] = []
    if not isinstance(frame, dict):
        return [f"{path}: assistant frame must be an object"]
    frame_type = frame.get("type")
    if frame_type not in {"start", "chunk", "end"}:
        return [f"{path}: assistant frame type must be start, chunk, or end"]
    common = ["type", "attemptId", "revision"]
    if not isinstance(frame.get("attemptId"), str) or frame.get("attemptId") == "":
        errors.append(f"{path}: attemptId must be a non-empty string")
    revision = frame.get("revision")
    if not safe_int(revision) or revision < 1:
        errors.append(f"{path}: revision must be a positive safe integer")
    if frame_type == "start":
        keys = common + ["turn", "step"] + (["startedAfterSeq"] if wire else [])
        exact_keys(frame, keys, "start frame", path, errors)
        if not nonneg_int(frame.get("turn")):
            errors.append(f"{path}: start turn must be a non-negative safe integer")
        if not nonneg_int(frame.get("step")):
            errors.append(f"{path}: start step must be a non-negative safe integer")
        if wire and not safe_int(frame.get("startedAfterSeq")):
            errors.append(f"{path}: start startedAfterSeq must be a safe integer")
    elif frame_type == "chunk":
        exact_keys(frame, common + ["index", "time", "chunk"], "chunk frame", path, errors)
        if not nonneg_int(frame.get("index")):
            errors.append(f"{path}: chunk index must be a non-negative safe integer")
        if not safe_int(frame.get("time")):
            errors.append(f"{path}: chunk time must be a safe integer")
        if not isinstance(frame.get("chunk"), dict) or not isinstance(frame.get("chunk", {}).get("type"), str):
            errors.append(f"{path}: chunk payload must be an object with a string type")
    else:
        exact_keys(frame, common + ["index", "outcome"], "end frame", path, errors)
        if not nonneg_int(frame.get("index")):
            errors.append(f"{path}: end index must be a non-negative safe integer")
        outcome = frame.get("outcome")
        if not isinstance(outcome, dict):
            errors.append(f"{path}: end outcome must be an object")
        else:
            kind = outcome.get("kind")
            if kind == "committed":
                exact_keys(outcome, ["kind", "eventType", "seq"], "committed outcome", path + ".outcome", errors)
                if outcome.get("eventType") not in SETTLEMENT_TYPES:
                    errors.append(f"{path}: committed eventType must be assistant/message or assistant/attempt")
                if not nonneg_int(outcome.get("seq")):
                    errors.append(f"{path}: committed seq must be a non-negative safe integer")
            elif kind == "abandoned":
                exact_keys(outcome, ["kind"], "abandoned outcome", path + ".outcome", errors)
            else:
                errors.append(f"{path}: end outcome kind must be committed or abandoned")
    return errors


@dataclass
class AttemptState:
    attempt_id: str
    start_pos: int
    turn: int
    step: int
    chunks: list[dict[str, Any]] = field(default_factory=list)
    ended: bool = False

    @property
    def next_index(self) -> int:
        return len(self.chunks)


@dataclass
class EventState:
    event: dict[str, Any]
    pos: int


class TraceValidator:
    def __init__(self, trace: dict[str, Any]):
        self.trace = trace
        self.options = trace.get("options", {}) if isinstance(trace.get("options", {}), dict) else {}
        self.errors: list[str] = []
        self.warnings: list[str] = []
        self.attempts: dict[str, AttemptState] = {}
        self.active: AttemptState | None = None
        self.events_by_seq: dict[int, EventState] = {}
        self.event_positions: list[EventState] = []
        self.expected_revision = self.options.get("initialRevision", 1)
        if not safe_int(self.expected_revision) or self.expected_revision < 1:
            self.expected_revision = 1
            self.errors.append("options.initialRevision must be a positive safe integer")

    def error(self, message: str) -> None:
        self.errors.append(message)

    def validate(self) -> list[str]:
        timeline = self.trace.get("timeline")
        if not isinstance(timeline, list):
            return ["timeline must be an array"]
        last_event_seq: int | None = None
        for pos, item in enumerate(timeline):
            ipath = f"timeline[{pos}]"
            if not isinstance(item, dict):
                self.error(f"{ipath}: item must be an object")
                continue
            kind = item.get("kind")
            if kind == "assistant-frame":
                self.accept_core_frame(pos, item.get("frame"))
            elif kind == "durable-event":
                event = item.get("event")
                seq = self.accept_durable_event(pos, event, "durable-event")
                if seq is not None:
                    if seq in self.events_by_seq:
                        self.error(f"{ipath}: duplicate durable session seq {seq}")
                    elif last_event_seq is not None and seq <= last_event_seq:
                        self.error(f"{ipath}: durable session seq {seq} is not after previous seq {last_event_seq}")
                    else:
                        self.events_by_seq[seq] = EventState(event, pos)
                        self.event_positions.append(EventState(event, pos))
                        last_event_seq = seq
                        if self.options.get("requireDenseSessionSeq") is True:
                            expected = 0 if len(self.event_positions) == 1 else self.event_positions[-2].event["seq"] + 1
                            if seq != expected:
                                self.error(f"{ipath}: durable session seq skipped expected seq {expected}")
            elif kind in {"follow-open", "follow-assistant-frame", "follow-durable-event"}:
                # Follow generations are checked in a second pass so their order
                # relative to core capture does not imply false causality.
                continue
            else:
                self.error(f"{ipath}: unknown item kind {kind!r}")
        if self.active is not None and self.options.get("requireCompleteAttempts", True) is not False:
            self.error(
                f"attempt {self.active.attempt_id}: started at timeline[{self.active.start_pos}] but has no end frame"
            )
        self.validate_cancellation_lifecycle_order()
        self.validate_follow_generations(timeline)
        return self.errors

    def accept_core_frame(self, pos: int, frame: Any) -> None:
        path = f"timeline[{pos}].frame"
        shape_errors = validate_frame_shape(frame, path, wire=False)
        self.errors.extend(shape_errors)
        if not isinstance(frame, dict):
            return
        revision = frame.get("revision")
        allow_restart = self.options.get("allowLifecycleRestart") is True
        if safe_int(revision) and revision >= 1:
            if allow_restart and frame.get("type") == "start" and revision == 1 and self.expected_revision != 1:
                self.expected_revision = 1
                self.active = None
            if revision != self.expected_revision:
                self.error(f"{path}: assistant frame skipped revision {self.expected_revision}")
            self.expected_revision = revision + 1
        frame_type = frame.get("type")
        attempt_id = frame.get("attemptId")
        if frame_type == "start":
            if self.active is not None:
                self.error(f"{path}: start {attempt_id} overlaps active attempt {self.active.attempt_id}")
            if attempt_id in self.attempts:
                self.error(f"{path}: attemptId {attempt_id} is reused")
            if nonneg_int(frame.get("turn")) and nonneg_int(frame.get("step")) and isinstance(attempt_id, str):
                self.active = AttemptState(attempt_id, pos, frame["turn"], frame["step"])
                self.attempts[attempt_id] = self.active
            return
        if frame_type == "chunk":
            attempt = self.active
            if attempt is None or attempt.attempt_id != attempt_id:
                self.error(f"{path}: chunk for unknown or inactive attempt {attempt_id}")
                return
            index = frame.get("index")
            if index != attempt.next_index:
                self.error(f"{path}: chunk index {index} is not dense expected index {attempt.next_index}")
            if isinstance(frame.get("chunk"), dict) and safe_int(frame.get("time")):
                attempt.chunks.append({"time": frame["time"], "chunk": frame["chunk"]})
            return
        if frame_type == "end":
            attempt = self.active
            if attempt is None or attempt.attempt_id != attempt_id:
                self.error(f"{path}: end for unknown or inactive attempt {attempt_id}")
                return
            self.active = None
            attempt.ended = True
            if frame.get("index") != len(attempt.chunks):
                self.error(f"{path}: end index {frame.get('index')} does not equal chunk count {len(attempt.chunks)}")
            self.validate_end_settlement(pos, attempt, frame)

    def validate_end_settlement(self, pos: int, attempt: AttemptState, frame: dict[str, Any]) -> None:
        path = f"timeline[{pos}].frame"
        outcome = frame.get("outcome")
        if not isinstance(outcome, dict):
            return
        if outcome.get("kind") == "abandoned":
            for state in self.event_positions:
                event = state.event
                if state.pos <= attempt.start_pos or state.pos >= pos:
                    continue
                if event.get("type") in SETTLEMENT_TYPES:
                    data = event.get("data", {})
                    if isinstance(data, dict) and data.get("turn") == attempt.turn and data.get("step") == attempt.step:
                        self.error(
                            f"{path}: abandoned attempt {attempt.attempt_id} has an assistant settlement at timeline[{state.pos}]"
                        )
            return
        if outcome.get("kind") != "committed":
            return
        seq = outcome.get("seq")
        event_type = outcome.get("eventType")
        state = self.events_by_seq.get(seq) if nonneg_int(seq) else None
        if state is None:
            self.error(f"{path}: committed end references seq {seq}, but that durable event was not committed before the end frame")
            return
        event = state.event
        if state.pos <= attempt.start_pos:
            self.error(f"{path}: committed settlement seq {seq} precedes its attempt start")
        if event.get("type") != event_type:
            self.error(f"{path}: committed eventType {event_type} does not match durable event type {event.get('type')}")
        if event.get("surfaceOp") is not None and event.get("surfaceOp") != "append":
            self.error(f"{path}: live assistant settlement seq {seq} is not an append-surface event")
        data = event.get("data")
        if not isinstance(data, dict):
            self.error(f"{path}: durable settlement seq {seq} data must be an object")
            return
        if data.get("turn") != attempt.turn or data.get("step") != attempt.step:
            self.error(f"{path}: settlement seq {seq} turn/step does not match its attempt")
        expanded, stream_errors = expand_assistant_stream(data.get("stream"), f"event seq {seq} data.stream")
        self.errors.extend(stream_errors)
        if not stream_errors and expanded != attempt.chunks:
            self.error(
                f"{path}: durable stream at seq {seq} does not exactly equal the attempt's timed chunk frames"
            )

    def accept_durable_event(self, pos: int, event: Any, label: str) -> int | None:
        path = f"timeline[{pos}].{label}"
        if not isinstance(event, dict):
            self.error(f"{path}: durable event must be an object")
            return None
        seq = event.get("seq")
        event_type = event.get("type")
        if not nonneg_int(seq):
            self.error(f"{path}: durable event seq must be a non-negative safe integer")
            seq = None
        if not isinstance(event_type, str):
            self.error(f"{path}: durable event type must be a string")
        elif event_type == "assistant/chunk":
            self.error(f"{path}: durable assistant/chunk events are forbidden; chunks are transient plus one compact settlement")
        if event_type in SETTLEMENT_TYPES:
            data = event.get("data")
            if not isinstance(data, dict):
                self.error(f"{path}: settlement data must be an object")
            else:
                _, stream_errors = expand_assistant_stream(data.get("stream"), f"{path}.data.stream")
                self.errors.extend(stream_errors)
                if event_type == "assistant/message" and data.get("interrupted") is True:
                    content = assistant_content(data)
                    if content is not None:
                        if len(content) == 0:
                            self.error(f"event seq {seq}: interrupted assistant/message must retain a non-empty visible prefix")
                        if any(isinstance(block, dict) and block.get("type") == "tool-call" for block in content):
                            self.error(f"event seq {seq}: interrupted assistant/message must not retain tool-call blocks")
        return seq

    def validate_cancellation_lifecycle_order(self) -> None:
        require_closure = self.options.get("requireLifecycleClosure") is True
        for state in self.event_positions:
            event = state.event
            if event.get("type") != "assistant/message":
                continue
            data = event.get("data")
            if not isinstance(data, dict) or data.get("interrupted") is not True:
                continue
            turn = data.get("turn")
            step = data.get("step")
            step_end = next(
                (item for item in self.event_positions
                 if item.event.get("type") == "step/end"
                 and isinstance(item.event.get("data"), dict)
                 and item.event["data"].get("turn") == turn
                 and item.event["data"].get("step") == step),
                None,
            )
            turn_end = next(
                (item for item in self.event_positions
                 if item.event.get("type") == "turn/end"
                 and isinstance(item.event.get("data"), dict)
                 and item.event["data"].get("turn") == turn),
                None,
            )
            if step_end is None:
                if require_closure:
                    self.error(f"event seq {event.get('seq')}: interrupted assistant/message has no matching step/end")
            elif state.pos >= step_end.pos:
                self.error(f"event seq {event.get('seq')}: interrupted assistant/message must commit before step/end")
            if turn_end is None:
                if require_closure:
                    self.error(f"event seq {event.get('seq')}: interrupted assistant/message has no matching turn/end")
            elif step_end is not None and step_end.pos >= turn_end.pos:
                self.error(f"event seq {event.get('seq')}: step/end must precede turn/end for an interrupted stream")

    def validate_follow_generations(self, timeline: list[Any]) -> None:
        expected_revision: int | None = None
        expected_seq: int | None = None
        last_applied_seq: int | None = None
        active: AttemptState | None = None
        attempts: set[str] = set()
        follow_seen = False
        for pos, item in enumerate(timeline):
            if not isinstance(item, dict):
                continue
            kind = item.get("kind")
            if kind == "follow-open":
                follow_seen = True
                path = f"timeline[{pos}].follow-open"
                cursor = item.get("cursor")
                if not safe_int(cursor):
                    self.error(f"{path}: cursor must be a safe integer")
                    continue
                if last_applied_seq is not None and cursor < last_applied_seq:
                    self.error(f"{path}: resumed at cursor {cursor} behind last applied entry seq {last_applied_seq}")
                baseline = item.get("assistantStream")
                require_baseline = self.options.get("requireAssistantBaseline", True) is not False
                if baseline is None:
                    if require_baseline:
                        self.error(f"{path}: session assistant stream omitted its opted-in opening baseline")
                    expected_revision = None
                elif not isinstance(baseline, dict):
                    self.error(f"{path}: assistantStream baseline must be an object")
                    expected_revision = None
                else:
                    revision = baseline.get("revision")
                    if not nonneg_int(revision):
                        self.error(f"{path}: assistantStream revision must be a non-negative safe integer")
                        revision = 0
                    expected_revision = revision + 1
                    opening = baseline.get("activeAttempt")
                    active = None
                    if opening is not None:
                        if not isinstance(opening, dict):
                            self.error(f"{path}: activeAttempt must be an object")
                        else:
                            exact_keys(
                                opening,
                                ["attemptId", "startedAfterSeq", "turn", "step", "nextIndex", "stream"],
                                "activeAttempt",
                                path + ".activeAttempt",
                                self.errors,
                            )
                            expanded, stream_errors = expand_assistant_stream(
                                opening.get("stream"), path + ".activeAttempt.stream"
                            )
                            self.errors.extend(stream_errors)
                            next_index = opening.get("nextIndex")
                            started_after = opening.get("startedAfterSeq")
                            if not nonneg_int(next_index):
                                self.error(f"{path}: activeAttempt nextIndex must be a non-negative safe integer")
                            elif not stream_errors and len(expanded) != next_index:
                                self.error(
                                    f"{path}: activeAttempt nextIndex {next_index} does not equal expanded stream chunk count {len(expanded)}"
                                )
                            if not safe_int(started_after):
                                self.error(f"{path}: activeAttempt startedAfterSeq must be a safe integer")
                            elif started_after > cursor:
                                self.error(f"{path}: activeAttempt startedAfterSeq {started_after} is after opening cursor {cursor}")
                            if isinstance(opening.get("attemptId"), str) and nonneg_int(opening.get("turn")) and nonneg_int(opening.get("step")) and nonneg_int(next_index):
                                active = AttemptState(opening["attemptId"], pos, opening["turn"], opening["step"])
                                active.chunks = expanded[:next_index] if not stream_errors else []
                                attempts.add(active.attempt_id)
                expected_seq = cursor + 1
                continue
            if kind == "follow-assistant-frame":
                follow_seen = True
                frame = item.get("frame")
                path = f"timeline[{pos}].frame"
                self.errors.extend(validate_frame_shape(frame, path, wire=True))
                if not isinstance(frame, dict):
                    continue
                revision = frame.get("revision")
                if safe_int(revision) and revision >= 1:
                    expected = expected_revision if expected_revision is not None else 1
                    if revision != expected:
                        self.error(f"{path}: session assistant stream skipped revision {expected}")
                    expected_revision = revision + 1
                frame_type = frame.get("type")
                attempt_id = frame.get("attemptId")
                if frame_type == "start":
                    if active is not None:
                        self.error(f"{path}: follow start {attempt_id} overlaps active attempt {active.attempt_id}")
                    if attempt_id in attempts:
                        self.error(f"{path}: follow attemptId {attempt_id} is reused")
                    if isinstance(attempt_id, str) and nonneg_int(frame.get("turn")) and nonneg_int(frame.get("step")):
                        active = AttemptState(attempt_id, pos, frame["turn"], frame["step"])
                        attempts.add(attempt_id)
                elif frame_type == "chunk":
                    if active is None or active.attempt_id != attempt_id:
                        # The Client fold intentionally ignores an unknown transient suffix;
                        # the physical sequence itself is still not a parity failure.
                        continue
                    if frame.get("index") != active.next_index:
                        self.error(f"{path}: follow chunk index {frame.get('index')} is not dense expected index {active.next_index}")
                    if isinstance(frame.get("chunk"), dict) and safe_int(frame.get("time")):
                        active.chunks.append({"time": frame["time"], "chunk": frame["chunk"]})
                elif frame_type == "end":
                    if active is None or active.attempt_id != attempt_id:
                        continue
                    if frame.get("index") != active.next_index:
                        self.error(f"{path}: follow end index {frame.get('index')} does not equal dense chunk count {active.next_index}")
                    active = None
                continue
            if kind == "follow-durable-event":
                follow_seen = True
                seq = self.accept_durable_event(pos, item.get("event"), "follow-durable-event")
                if seq is None:
                    continue
                if expected_seq is not None and seq != expected_seq:
                    self.error(f"timeline[{pos}]: session event stream skipped seq {expected_seq}")
                if expected_seq is None and last_applied_seq is not None and seq <= last_applied_seq:
                    self.error(f"timeline[{pos}]: durable event seq {seq} overlaps last applied seq {last_applied_seq}")
                expected_seq = seq + 1
                last_applied_seq = seq if last_applied_seq is None else max(last_applied_seq, seq)
        if follow_seen and self.options.get("requireFollowOpen", False) is True and expected_seq is None:
            self.error("follow trace has no follow-open snapshot")


def assistant_content(data: dict[str, Any]) -> list[Any] | None:
    message = data.get("message")
    if isinstance(message, dict) and isinstance(message.get("content"), list):
        return message["content"]
    if isinstance(data.get("blocks"), list):
        return data["blocks"]
    if isinstance(data.get("content"), list):
        return data["content"]
    return None


def validate_trace(trace: dict[str, Any]) -> list[str]:
    if trace.get("schema") != SCHEMA:
        return [f"schema must be {SCHEMA!r}"]
    return TraceValidator(trace).validate()


def load_trace(path: Path) -> tuple[dict[str, Any] | None, str | None]:
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except Exception as error:  # JSON and filesystem failures share one CLI report.
        return None, f"{path}: cannot load JSON: {error}"
    if not isinstance(value, dict):
        return None, f"{path}: top-level trace must be an object"
    return value, None


def check_file(path: Path) -> dict[str, Any]:
    trace, load_error = load_trace(path)
    if load_error is not None:
        return {"file": str(path), "valid": False, "errors": [load_error], "expectationMet": False}
    assert trace is not None
    errors = validate_trace(trace)
    expectation = trace.get("expect", {})
    expected_valid = expectation.get("valid") if isinstance(expectation, dict) else None
    expected_errors = expectation.get("errors", []) if isinstance(expectation, dict) else []
    expectation_met = True
    if expected_valid is True and errors:
        expectation_met = False
    if expected_valid is False and not errors:
        expectation_met = False
    if isinstance(expected_errors, list):
        for needle in expected_errors:
            if isinstance(needle, str) and not any(needle in error for error in errors):
                expectation_met = False
                errors.append(f"expectation missing error containing {needle!r}")
    return {
        "file": str(path),
        "name": trace.get("name"),
        "valid": not errors,
        "errors": errors,
        "expectedValid": expected_valid,
        "expectationMet": expectation_met,
    }


def scenario_files(root: Path) -> list[Path]:
    return sorted((root / "scenarios").glob("*.json"))


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Validate DeepSeek Harness assistant stream/event ordering traces.")
    parser.add_argument("traces", nargs="*", type=Path, help="trace JSON files")
    parser.add_argument("--self-test", action="store_true", help="validate every scenario beside this script")
    parser.add_argument("--json", action="store_true", help="write machine-readable JSON report")
    args = parser.parse_args(argv)

    root = Path(__file__).resolve().parent
    paths = scenario_files(root) if args.self_test else args.traces
    if not paths:
        print("no trace files supplied", file=sys.stderr)
        return 2
    reports = [check_file(path) for path in paths]
    if args.self_test:
        failed = any(not report["expectationMet"] for report in reports)
    else:
        failed = any((not report["valid"]) or (not report["expectationMet"]) for report in reports)
    if args.json:
        print(json.dumps({"schema": "dsh-stream-event-check-report/v1", "ok": not failed, "reports": reports}, indent=2))
    else:
        for report in reports:
            label = report.get("name") or report["file"]
            scenario_ok = report["expectationMet"] if args.self_test else report["valid"] and report["expectationMet"]
            if scenario_ok:
                suffix = " (expected violation)" if report["expectedValid"] is False else ""
                print(f"PASS {label}{suffix}")
            else:
                print(f"FAIL {label}")
                for error in report["errors"]:
                    print(f"  - {error}")
                if not report["expectationMet"]:
                    print("  - scenario expectation was not met")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
