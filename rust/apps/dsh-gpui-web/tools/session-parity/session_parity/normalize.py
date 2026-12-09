"""Capture normalization rules for goal-10.6 wire parity.

The default policy is intentionally strict about durable sequence numbers:
seq values are semantic and are never renumbered. IDs, timestamps, and machine
paths are the only volatile facts normalized before exact comparison.
"""

import re

from .jsonutil import deep_copy


class NormalizeError(ValueError):
    pass


GENERATED_UUID_RE = re.compile(
    r"^(?:[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}|"
    r"[A-Za-z][A-Za-z0-9_]{0,40}-[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$",
    re.IGNORECASE,
)
TIMESTAMP_KEYS = frozenset(("time", "time0", "createdat", "updatedat", "startedat", "endedat"))
SEQ_ORDERINGS = frozenset(("strict", "canonical"))
TIMESTAMP_MODES = frozenset(("order", "presence", "off"))


def looks_generated_id(value):
    """Whether a string has the shape of a per-run generated identity."""
    return isinstance(value, str) and bool(GENERATED_UUID_RE.match(value))


def is_timestamp_key(key):
    compact = str(key).lower()
    if compact in TIMESTAMP_KEYS:
        return True
    if compact in ("clienttimezone", "timezone"):
        return False
    return compact.endswith("at") or compact.endswith("time")


def logical_token(label):
    """Normalize a capture identity-binding label to scenario token syntax."""
    if label.startswith("$"):
        return label
    if "." in label:
        kind, name = label.split(".", 1)
        return "$%s:%s" % (kind, name)
    return "$id:%s" % label


def event_entry_seq(value):
    if not isinstance(value, dict) or value.get("type") != "event":
        return None
    event = value.get("event")
    if not isinstance(event, dict):
        return None
    seq = event.get("seq")
    if isinstance(seq, int) and not isinstance(seq, bool):
        return seq
    return None


def is_event_entry_array(value):
    return isinstance(value, list) and bool(value) and all(event_entry_seq(item) is not None for item in value)


def path_display(path):
    rendered = "$"
    for part in path:
        if isinstance(part, int):
            rendered += "[%d]" % part
        else:
            rendered += "." + str(part)
    return rendered


class NormalizePolicy(object):
    """Normalization options.

    timestamps:
      order    replace timestamp values with first-occurrence order tokens,
               preserving equality inside one capture (default)
      presence replace every timestamp with the same presence token
      off      leave timestamps unchanged
    seq_ordering:
      strict   never reorder arrays; report non-increasing event seq order
      canonical stable-sort nested durable event-entry arrays by seq while
               recording a diagnostic (top-level stream frames are never sorted)
    """

    def __init__(
        self,
        ids=True,
        timestamps="order",
        paths=True,
        seq_ordering="strict",
        preserve_ids=None,
        path_map=None,
    ):
        if timestamps not in TIMESTAMP_MODES:
            raise NormalizeError("timestamps must be one of %s" % sorted(TIMESTAMP_MODES))
        if seq_ordering not in SEQ_ORDERINGS:
            raise NormalizeError("seq_ordering must be one of %s" % sorted(SEQ_ORDERINGS))
        self.ids = bool(ids)
        self.timestamps = timestamps
        self.paths = bool(paths)
        self.seq_ordering = seq_ordering
        self.preserve_ids = frozenset(preserve_ids or ())
        self.path_map = dict(path_map or {})

    def describe(self):
        return {
            "ids": self.ids,
            "timestamps": self.timestamps,
            "paths": self.paths,
            "seqOrdering": self.seq_ordering,
            "preserveIds": sorted(self.preserve_ids),
            "pathPlaceholders": sorted(self.path_map),
        }


def path_map_from_header(header):
    """Merge explicit pathMap with conventional environment roots."""
    result = {}
    environment = header.get("environment", {})
    for key, placeholder in (
        ("homeDir", "$HOME"),
        ("repoRoot", "$REPO"),
        ("workspaceRoot", "$WORKSPACE"),
        ("sessionsRoot", "$SESSIONS_ROOT"),
    ):
        value = environment.get(key)
        if isinstance(value, str) and value.startswith("/"):
            result[placeholder] = value
    for placeholder, concrete in header.get("pathMap", {}).items():
        if isinstance(placeholder, str) and isinstance(concrete, str):
            result[placeholder] = concrete
    return result


def policy_from_capture(header, overrides=None):
    overrides = overrides or {}
    normalization = overrides.get("normalization", overrides)
    return NormalizePolicy(
        ids=normalization.get("ids", True),
        timestamps=normalization.get("timestamps", "order"),
        paths=normalization.get("paths", True),
        seq_ordering=normalization.get("seqOrdering", "strict"),
        preserve_ids=normalization.get("preserveIds", ()),
        path_map=path_map_from_header(header),
    )


class Normalizer(object):
    """One-capture normalizer. Do not reuse it across oracle and native runs."""

    def __init__(self, policy, identity_bindings=None):
        self.policy = policy
        self.identity_bindings = dict(identity_bindings or {})
        self.binding_tokens = dict((concrete, logical_token(label)) for label, concrete in self.identity_bindings.items())
        self.generated_ids = {}
        self.timestamps = {}
        self.diagnostics = []
        pairs = []
        for placeholder, concrete in self.policy.path_map.items():
            if placeholder and concrete:
                pairs.append((concrete, placeholder))
        self.path_pairs = sorted(pairs, key=lambda pair: len(pair[0]), reverse=True)

    def generated_token(self, value):
        if value not in self.generated_ids:
            self.generated_ids[value] = "$id:%d" % (len(self.generated_ids) + 1)
        return self.generated_ids[value]

    def timestamp_token(self, value):
        if self.policy.timestamps == "presence":
            return "$time"
        key = canonical_number(value)
        if key not in self.timestamps:
            self.timestamps[key] = "$time:%d" % (len(self.timestamps) + 1)
        return self.timestamps[key]

    def normalize_string(self, value):
        if value.startswith("$"):
            return value
        if self.policy.ids and value not in self.policy.preserve_ids:
            bound = self.binding_tokens.get(value)
            if bound is not None:
                return bound
            if looks_generated_id(value):
                return self.generated_token(value)
        if self.policy.paths:
            for concrete, placeholder in self.path_pairs:
                if concrete and concrete in value:
                    value = value.replace(concrete, placeholder)
        return value

    def normalize(self, value, path=()):
        if isinstance(value, dict):
            out = {}
            for key in sorted(value):
                item = value[key]
                if self.policy.timestamps != "off" and is_timestamp_key(key) and is_json_number(item):
                    out[key] = self.timestamp_token(item)
                else:
                    out[key] = self.normalize(item, path + (str(key),))
            return out
        if isinstance(value, list):
            normalized = [self.normalize(item, path + (index,)) for index, item in enumerate(value)]
            if is_event_entry_array(normalized):
                seqs = [event_entry_seq(item) for item in normalized]
                ordered = all(left < right for left, right in zip(seqs, seqs[1:]))
                if not ordered:
                    self.diagnostics.append({
                        "kind": "event-seq-order",
                        "path": path_display(path),
                        "seqs": list(seqs),
                        "message": "durable event-entry array is not strictly increasing by seq",
                    })
                if self.policy.seq_ordering == "canonical" and not ordered:
                    normalized = [
                        item for _, item in sorted(zip(seqs, normalized), key=lambda pair: pair[0])
                    ]
            return normalized
        if isinstance(value, str):
            return self.normalize_string(value)
        return value


def canonical_number(value):
    if isinstance(value, int) and not isinstance(value, bool):
        return ("int", value)
    if isinstance(value, float):
        return ("float", value)
    return ("other", repr(value))


def is_json_number(value):
    return (isinstance(value, int) or isinstance(value, float)) and not isinstance(value, bool)


def normalize_value(value, policy=None, identity_bindings=None):
    normalizer = Normalizer(policy or NormalizePolicy(), identity_bindings)
    normalized = normalizer.normalize(value)
    return normalized, normalizer.diagnostics


def normalize_capture(capture, policy=None):
    """Normalize operations in one validated capture without mutating it."""
    header = deep_copy(capture["header"])
    policy = policy or policy_from_capture(header)
    normalizer = Normalizer(policy, header.get("identityBindings", {}))
    operations = []
    for operation in capture["operations"]:
        copied = deep_copy(operation)
        copied["request"] = normalizer.normalize(copied.get("request", {}), ("request",))
        if copied.get("type") == "unary":
            copied["outcome"] = normalizer.normalize(copied.get("outcome", {}), ("outcome",))
        else:
            copied["frames"] = normalizer.normalize(copied.get("frames", []), ("frames",))
            copied["terminal"] = normalizer.normalize(copied.get("terminal", {}), ("terminal",))
        operations.append(copied)
    header["normalization"] = policy.describe()
    header["normalizationDiagnostics"] = normalizer.diagnostics
    return {"header": header, "operations": operations, "source": capture.get("source", "<memory>")}
