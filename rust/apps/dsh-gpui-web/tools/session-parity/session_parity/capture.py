"""Validation and IO for the oracle/native Session wire capture format.

A capture is a JSONL file. Line 1 is the capture header. Every later line is
one logical unary or stream operation in invocation order. The format is
logical rather than transport-private, so the oracle Typert adapters and the
native web-backend adapters emit the same records even though their transports
are different.
"""

import re
from pathlib import Path

from . import CAPTURE_FORMAT
from .jsonutil import deep_copy, read_jsonl, write_jsonl


class CaptureError(ValueError):
    pass


ENDPOINT_RE = re.compile(r"^session/[A-Za-z0-9]+$")
SIDES = frozenset(("oracle", "native"))
STREAM_TERMINALS = frozenset(("end", "error", "cancelled", "capture-ended"))


def _is_int(value):
    return isinstance(value, int) and not isinstance(value, bool)


def validate_header(header, errors):
    if header.get("type") != "capture":
        errors.append("line 1 type must be 'capture'")
    if header.get("captureFormat") != CAPTURE_FORMAT:
        errors.append("line 1 captureFormat must be %r" % CAPTURE_FORMAT)
    if header.get("side") not in SIDES:
        errors.append("capture side must be 'oracle' or 'native'")
    for key in ("scenarioId", "runId", "capturedAt"):
        if not isinstance(header.get(key), str) or not header.get(key):
            errors.append("capture header %s must be a non-empty string" % key)
    if not isinstance(header.get("captureComplete"), bool):
        errors.append("capture header captureComplete must be boolean")
    for key in ("implementation", "environment", "identityBindings", "pathMap", "transport"):
        if key in header and not isinstance(header[key], dict):
            errors.append("capture header %s must be an object when present" % key)
    for key, value in header.get("identityBindings", {}).items():
        if not isinstance(key, str) or not key:
            errors.append("identityBindings keys must be non-empty logical labels")
        if not isinstance(value, str) or not value:
            errors.append("identityBindings[%r] must be a non-empty concrete id" % key)
    for key, value in header.get("pathMap", {}).items():
        if not isinstance(key, str) or not key.startswith("$"):
            errors.append("pathMap keys must be placeholders such as $HOME")
        if not isinstance(value, str) or not value.startswith("/"):
            errors.append("pathMap[%r] must be an absolute path" % key)


def validate_common_operation(operation, errors):
    kind = operation.get("type")
    if kind not in ("unary", "stream"):
        errors.append("operation type must be 'unary' or 'stream'")
    if operation.get("captureFormat") != CAPTURE_FORMAT:
        errors.append("operation captureFormat must be %r" % CAPTURE_FORMAT)
    if not _is_int(operation.get("captureSeq")) or operation.get("captureSeq") < 0:
        errors.append("operation captureSeq must be a non-negative integer")
    if not isinstance(operation.get("operation"), str) or not operation.get("operation"):
        errors.append("operation operation must be a non-empty string")
    endpoint = operation.get("endpoint")
    if not isinstance(endpoint, str) or not ENDPOINT_RE.match(endpoint):
        errors.append("operation endpoint must be a session/<method> endpoint")
    if not isinstance(operation.get("request"), dict):
        errors.append("operation request must be an object")
    for key in ("capture", "transport", "raw"):
        if key in operation and not isinstance(operation[key], dict):
            errors.append("operation %s must be an object when present" % key)


def validate_unary(operation, errors):
    outcome = operation.get("outcome")
    if not isinstance(outcome, dict):
        errors.append("unary operation requires an outcome object")
        return
    status = outcome.get("status")
    if status not in ("ok", "error"):
        errors.append("unary outcome.status must be 'ok' or 'error'")
    if status == "error" and not isinstance(outcome.get("error"), dict):
        errors.append("unary error outcome requires an error object")


def validate_stream(operation, errors):
    frames = operation.get("frames")
    if not isinstance(frames, list):
        errors.append("stream operation requires a frames array")
        frames = []
    for index, frame in enumerate(frames):
        if not isinstance(frame, dict):
            errors.append("stream frame %d must be an object" % index)
            continue
        if frame.get("index") != index:
            errors.append("stream frame %d index must be dense and zero-based" % index)
        if frame.get("direction") not in ("down", "up"):
            errors.append("stream frame %d direction must be 'down' or 'up'" % index)
        if frame.get("type") != "item":
            errors.append("stream frame %d type must be 'item'; errors and ends live in terminal" % index)
        if frame.get("direction") == "down" and "value" not in frame:
            errors.append("downlink stream frame %d requires value" % index)
    terminal = operation.get("terminal")
    if not isinstance(terminal, dict):
        errors.append("stream operation requires a terminal object")
        return
    kind = terminal.get("type")
    if kind not in STREAM_TERMINALS:
        errors.append("stream terminal.type must be one of %s" % sorted(STREAM_TERMINALS))
    if kind == "error" and not isinstance(terminal.get("error"), dict):
        errors.append("stream error terminal requires an error object")
    if kind == "capture-ended":
        if not isinstance(terminal.get("reason"), str) or not terminal.get("reason"):
            errors.append("capture-ended terminal requires a non-empty reason")
        if not _is_int(terminal.get("afterItems")) or terminal.get("afterItems") < 0:
            errors.append("capture-ended terminal requires non-negative integer afterItems")


def validate_operation(operation, errors):
    validate_common_operation(operation, errors)
    if operation.get("type") == "unary":
        validate_unary(operation, errors)
    elif operation.get("type") == "stream":
        validate_stream(operation, errors)


def validate_capture_records(records, source="<memory>"):
    """Validate raw JSONL records and return a capture dictionary."""
    errors = []
    if not records:
        raise CaptureError("%s: capture is empty" % source)
    header = deep_copy(records[0])
    validate_header(header, errors)
    operations = []
    seen_names = set()
    seen_seqs = set()
    for position, record in enumerate(records[1:], 2):
        before = len(errors)
        validate_operation(record, errors)
        if len(errors) == before:
            name = record["operation"]
            seq = record["captureSeq"]
            if name in seen_names:
                errors.append("duplicate operation id %r" % name)
            if seq in seen_seqs:
                errors.append("duplicate captureSeq %r" % seq)
            seen_names.add(name)
            seen_seqs.add(seq)
            operations.append(deep_copy(record))
    if errors:
        raise CaptureError("%s: invalid capture: %s" % (source, "; ".join(errors)))
    operations.sort(key=lambda item: item["captureSeq"])
    return {"header": header, "operations": operations, "source": str(source)}


def load_capture(path):
    return validate_capture_records(read_jsonl(path, allow_blank=False), Path(path))


def write_capture(path, capture):
    validate_capture_records([capture["header"]] + list(capture["operations"]), "capture-to-write")
    write_jsonl(path, [capture["header"]] + list(capture["operations"]))


def operation_map(capture):
    return dict((operation["operation"], operation) for operation in capture["operations"])


def capture_is_complete(capture):
    return capture["header"].get("captureComplete") is True
