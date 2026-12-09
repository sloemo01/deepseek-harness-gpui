"""Small JSON/JSONL helpers shared by the Session parity harness."""

import copy
import hashlib
import json
from pathlib import Path


class JsonlError(ValueError):
    """One malformed JSONL line."""

    def __init__(self, path, line_number, message):
        self.path = str(path)
        self.line_number = line_number
        super().__init__("%s:%s: %s" % (path, line_number, message))


def read_jsonl(path, allow_blank=True):
    """Read one JSONL file as a list of objects.

    Every nonblank line must be a JSON object. Blank lines are ignored only so
    scenario files may use spacing between logical groups.
    """
    records = []
    path = Path(path)
    with path.open("r", encoding="utf-8") as handle:
        for line_number, raw in enumerate(handle, 1):
            if not raw.strip():
                if allow_blank:
                    continue
                raise JsonlError(path, line_number, "blank lines are not valid capture records")
            try:
                value = json.loads(raw)
            except json.JSONDecodeError as error:
                raise JsonlError(path, line_number, "invalid JSON: %s" % error)
            if not isinstance(value, dict):
                raise JsonlError(path, line_number, "JSONL record must be an object")
            records.append(value)
    return records


def write_jsonl(path, records):
    """Write records as compact UTF-8 JSONL, creating the parent directory."""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="\n") as handle:
        for record in records:
            handle.write(json.dumps(record, ensure_ascii=False, sort_keys=True, separators=(",", ":")))
            handle.write("\n")


def write_json(path, value):
    """Write one pretty JSON document, creating the parent directory."""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def read_json(path):
    with Path(path).open("r", encoding="utf-8") as handle:
        return json.load(handle)


def canonical_json(value):
    """Canonical JSON used for semantic hashes and stable diff previews."""
    return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"), allow_nan=False)


def sha256_text(text):
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha256_file(path):
    digest = hashlib.sha256()
    with Path(path).open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def deep_copy(value):
    return copy.deepcopy(value)


def preview_json(value, limit=320):
    """A bounded canonical JSON preview suitable for a mismatch report."""
    text = canonical_json(value)
    if len(text) <= limit:
        return text
    return text[: max(0, limit - 1)] + "…"
