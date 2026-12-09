"""Durable proof extraction hooks.

Proof hooks operate only on files that already exist after a run. They never
start a host or app. The default hooks produce hashes and normalized semantic
summaries rather than copying private session content into proof bundles.
"""

import json
import subprocess
import tempfile
from pathlib import Path

from . import PROOF_MANIFEST_FORMAT
from .jsonutil import canonical_json, read_json, sha256_bytes, sha256_file, sha256_text, write_json
from .normalize import NormalizePolicy, Normalizer
from .redaction import redact_value


class ProofError(ValueError):
    pass


ZSTD_MAGIC = 0xFD2FB528


def scan_zstd_frames(data, max_frames=None):
    """Scan concatenated Zstandard frame boundaries without decompressing.

    This is a Python port of the oracle persistence scanner. It identifies
    complete frames and the byte offset of a torn final frame; it does not
    validate compressed payloads.
    """
    frames = []
    offset = 0
    torn_start = None
    limit = max_frames if max_frames is not None else 2 ** 63 - 1

    def torn(start):
        return start

    while offset < len(data):
        start = offset
        if len(data) - offset < 4:
            torn_start = torn(start)
            break
        if int.from_bytes(data[offset:offset + 4], "little") != ZSTD_MAGIC:
            raise ProofError("corrupt Zstandard session log: invalid frame magic at byte %d" % offset)
        offset += 4
        if offset == len(data):
            torn_start = torn(start)
            break
        descriptor = data[offset]
        offset += 1
        if descriptor & 0x18:
            raise ProofError("corrupt Zstandard session log: reserved frame-header bit at byte %d" % (offset - 1))
        content_size_flag = descriptor >> 6
        single_segment = bool(descriptor & 0x20)
        checksum = bool(descriptor & 0x04)
        dictionary_flag = descriptor & 0x03
        dictionary_bytes = 4 if dictionary_flag == 3 else dictionary_flag
        content_size_bytes = (1 if single_segment else 0) if content_size_flag == 0 else 1 << content_size_flag
        remaining_header_bytes = (0 if single_segment else 1) + dictionary_bytes + content_size_bytes
        if len(data) - offset < remaining_header_bytes:
            torn_start = torn(start)
            break
        offset += remaining_header_bytes
        complete = False
        while True:
            if len(data) - offset < 3:
                torn_start = torn(start)
                break
            block_header = int.from_bytes(data[offset:offset + 3], "little")
            offset += 3
            last_block = bool(block_header & 1)
            block_type = (block_header >> 1) & 0x03
            block_size = block_header >> 3
            if block_type == 0x03:
                raise ProofError("corrupt Zstandard session log: reserved block type at byte %d" % (offset - 3))
            payload_bytes = 1 if block_type == 0x01 else block_size
            if len(data) - offset < payload_bytes:
                torn_start = torn(start)
                break
            offset += payload_bytes
            if last_block:
                complete = True
                break
        if not complete:
            break
        if checksum:
            if len(data) - offset < 4:
                torn_start = torn(start)
                break
            offset += 4
        frames.append({"start": start, "end": offset})
        if len(frames) >= limit:
            break
    return {"frames": frames, "tornStart": torn_start}


def decompress_zstd_jsonl(path):
    """Decompress one concatenated-frame session log through the local Node hook."""
    helper = Path(__file__).resolve().parent.parent / "bin" / "decompress-zstd-jsonl.mjs"
    if not helper.exists():
        raise ProofError("zstd extraction hook is missing: %s" % helper)
    with tempfile.TemporaryDirectory(prefix="session-parity-proof-") as temporary:
        output = Path(temporary) / "session.jsonl"
        command = ["node", str(helper), str(path), str(output)]
        try:
            completed = subprocess.run(
                command,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                check=False,
                timeout=30,
            )
        except (OSError, subprocess.SubprocessError) as error:
            raise ProofError("zstd extraction hook failed to run: %s" % error)
        if completed.returncode != 0:
            stderr = completed.stderr.decode("utf-8", "replace").strip()
            raise ProofError("zstd extraction hook failed: %s" % (stderr or "exit %d" % completed.returncode))
        try:
            return output.read_bytes()
        except OSError as error:
            raise ProofError("zstd extraction hook produced no plaintext: %s" % error)


def parse_session_jsonl_bytes(data, source):
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError as error:
        raise ProofError("%s is not UTF-8 JSONL plaintext: %s" % (source, error))
    records = []
    for line_number, raw in enumerate(text.splitlines(), 1):
        if not raw.strip():
            continue
        try:
            value = json.loads(raw)
        except json.JSONDecodeError as error:
            raise ProofError("%s:%d invalid JSONL: %s" % (source, line_number, error))
        if not isinstance(value, dict):
            raise ProofError("%s:%d session JSONL record must be an object" % (source, line_number))
        records.append(value)
    if not records:
        raise ProofError("%s: session JSONL is empty" % source)
    return records


def session_jsonl_summary(path, spec):
    """Extract a hash-plus-shape proof summary from one session JSONL artifact."""
    path = Path(path)
    raw = path.read_bytes()
    compressed = path.suffix == ".zstd" or raw[:4] == ZSTD_MAGIC.to_bytes(4, "little")
    frame_info = None
    if compressed:
        frame_info = scan_zstd_frames(raw)
        if frame_info["tornStart"] is not None and not spec.get("allowTornFinalFrame", False):
            raise ProofError(
                "zstd session log has a torn final frame at byte %d; set allowTornFinalFrame only for crash-recovery proof specs"
                % frame_info["tornStart"]
            )
        plaintext = decompress_zstd_jsonl(path)
        container = "zstd-jsonl"
    else:
        plaintext = raw
        container = "jsonl"
    records = parse_session_jsonl_bytes(plaintext, path)
    header = records[0]

    def storage_event(record):
        # Current v4 storage writes one event per row. Accept a journal-shaped
        # {"type":"event","event":...} row as evidence input too, without
        # canonicalizing away that outer storage difference.
        nested = record.get("event")
        if record.get("type") == "event" and isinstance(nested, dict):
            return nested
        return record

    events = []
    for record in records[1:]:
        candidate = storage_event(record)
        if isinstance(candidate.get("seq"), int) and not isinstance(candidate.get("seq"), bool):
            events.append(candidate)
    seqs = [event["seq"] for event in events]
    ordered = all(left < right for left, right in zip(seqs, seqs[1:]))
    type_counts = {}
    for event in events:
        event_type = event.get("type")
        if isinstance(event_type, str):
            type_counts[event_type] = type_counts.get(event_type, 0) + 1
    policy = NormalizePolicy(
        ids=spec.get("normalizeIds", True),
        timestamps=spec.get("timestamps", "order"),
        paths=spec.get("normalizePaths", True),
        seq_ordering="strict",
        path_map=spec.get("pathMap", {}),
    )
    normalizer = Normalizer(policy, spec.get("identityBindings", {}))
    normalized_records = normalizer.normalize(records)
    canonical = canonical_json(normalized_records)
    summary = {
        "container": container,
        "lineCount": len(records),
        "eventCount": len(events),
        "firstSeq": seqs[0] if seqs else None,
        "lastSeq": seqs[-1] if seqs else None,
        "seqsStrictlyIncreasing": ordered,
        "typeCounts": dict(sorted(type_counts.items())),
        "header": {
            "version": header.get("version"),
            "isSeeded": header.get("isSeeded"),
            "origin": header.get("origin"),
            "hasCwd": "cwd" in header,
            "hasParentSession": "parentSession" in header,
        },
        "canonicalSha256": sha256_text(canonical),
        "normalizationDiagnostics": normalizer.diagnostics,
    }
    if frame_info is not None:
        summary["zstd"] = {
            "completeFrames": len(frame_info["frames"]),
            "tornStart": frame_info["tornStart"],
        }
    return {
        "status": "ok",
        "sha256Raw": sha256_bytes(raw),
        "bytes": len(raw),
        "summary": summary,
    }


class ProofContext(object):
    """Resolution context passed to extraction hooks."""

    def __init__(self, roots=None, side=None, scenario_id=None, base_dir=None):
        self.roots = dict(roots or {})
        self.side = side
        self.scenario_id = scenario_id
        self.base_dir = Path(base_dir or ".").resolve()

    def resolve_path(self, raw):
        if not isinstance(raw, str) or not raw:
            raise ProofError("proof path must be a non-empty string")
        for name in sorted(self.roots, key=len, reverse=True):
            root = self.roots[name]
            token = "$" + name
            if raw == token or raw.startswith(token + "/"):
                suffix = raw[len(token):].lstrip("/")
                root_path = Path(root)
                if not root_path.is_absolute():
                    root_path = self.base_dir / root_path
                return (root_path / suffix).resolve()
        path = Path(raw)
        if not path.is_absolute():
            path = self.base_dir / path
        return path.resolve()


class FileHashHook(object):
    name = "file-hash"

    def extract(self, spec, context):
        path = context.resolve_path(spec["path"])
        if not path.is_file():
            raise ProofError("file-hash artifact does not exist or is not a file: %s" % path)
        return {
            "status": "ok",
            "sha256Raw": sha256_file(path),
            "bytes": path.stat().st_size,
        }


class SessionJsonlHook(object):
    name = "session-jsonl"

    def extract(self, spec, context):
        path = context.resolve_path(spec["path"])
        if path.is_dir():
            plain = path / "session.v4.jsonl"
            compressed = path / "session.v4.jsonl.zstd"
            if compressed.is_file():
                path = compressed
            elif plain.is_file():
                path = plain
            else:
                raise ProofError("session-jsonl artifact directory has no session.v4.jsonl[.zstd]: %s" % path)
        if not path.is_file():
            raise ProofError("session-jsonl artifact does not exist: %s" % path)
        return session_jsonl_summary(path, spec)


def default_hooks():
    hooks = (FileHashHook(), SessionJsonlHook())
    return dict((hook.name, hook) for hook in hooks)


def extract_proof(specs, context, hooks=None):
    """Extract all proof specs, converting hook failures into artifact errors."""
    hooks = hooks or default_hooks()
    artifacts = []
    for spec in specs:
        artifact = {
            "id": spec.get("id"),
            "hook": spec.get("hook"),
            "path": spec.get("path"),
            "required": spec.get("required", True),
        }
        try:
            hook = hooks.get(spec.get("hook"))
            if hook is None:
                raise ProofError("unknown proof hook %r" % spec.get("hook"))
            artifact.update(hook.extract(spec, context))
        except (OSError, ProofError, ValueError) as error:
            artifact.update({"status": "error", "error": redact_value(str(error))})
        artifacts.append(artifact)
    return artifacts


def load_proof_plan(path):
    path = Path(path)
    plan = read_json(path)
    if not isinstance(plan, dict) or plan.get("proofPlanFormat") != "dsh.session-proof-plan/v1":
        raise ProofError("%s: proofPlanFormat must be dsh.session-proof-plan/v1" % path)
    if not isinstance(plan.get("artifacts"), list):
        raise ProofError("%s: proof plan artifacts must be an array" % path)
    return plan


def extract_plan(path):
    path = Path(path).resolve()
    plan = load_proof_plan(path)
    context = ProofContext(
        roots=plan.get("roots", {}),
        side=plan.get("side"),
        scenario_id=plan.get("scenarioId"),
        base_dir=path.parent,
    )
    artifacts = extract_proof(plan["artifacts"], context)
    errors = [artifact for artifact in artifacts if artifact.get("status") != "ok"]
    return {
        "proofManifestFormat": PROOF_MANIFEST_FORMAT,
        "scenarioId": plan.get("scenarioId"),
        "side": plan.get("side"),
        "status": "error" if errors else "ok",
        "artifacts": artifacts,
    }


def write_proof_manifest(path, manifest):
    write_json(path, manifest)
