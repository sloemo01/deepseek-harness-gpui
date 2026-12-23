"""Redaction for captures, proof manifests, and mismatch reports.

Redaction is deliberately conservative about keys and deliberately narrow about
payload values: session event data must remain useful for parity debugging,
while credentials, cookies, tokens, and path identity must not leak into proof
bundles.
"""

import re

from .jsonutil import deep_copy


SENSITIVE_KEY_PARTS = frozenset((
    "apikey",
    "authorization",
    "auth",
    "cookie",
    "credential",
    "password",
    "passwd",
    "privatekey",
    "secret",
    "token",
))

BEARER_RE = re.compile(r"(?i)\b(bearer\s+)[A-Za-z0-9._~+/=-]{8,}")
JWT_RE = re.compile(r"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b")
QUERY_SECRET_RE = re.compile(
    r"(?i)(\b(?:access_token|api_key|apikey|auth_token|token|secret|password|signature|sig)=)([^\s&\"']+)"
)
HEADER_SECRET_RE = re.compile(r"(?i)\b((?:authorization|cookie|x-api-key)\s*[:=]\s*)([^\s;]+)")


def compact_key(key):
    return "".join(ch for ch in str(key).lower() if ch.isalnum())


def is_sensitive_key(key):
    compact = compact_key(key)
    if compact in SENSITIVE_KEY_PARTS:
        return True
    return any(compact.startswith(part) or compact.endswith(part) for part in SENSITIVE_KEY_PARTS if len(part) >= 5)


class RedactionPolicy(object):
    """Path and string redaction policy.

    path_replacements is a sequence of (concrete, replacement) pairs. Longest
    concrete paths win so nested workspace roots do not partially redact their
    parent home path.
    """

    def __init__(self, path_replacements=None, redact_paths=True):
        self.path_replacements = sorted(
            tuple(path_replacements or ()),
            key=lambda pair: len(pair[0]),
            reverse=True,
        )
        self.redact_paths = redact_paths

    def redact_text(self, text):
        redacted = BEARER_RE.sub(r"\1<redacted>", text)
        redacted = JWT_RE.sub("<redacted:jwt>", redacted)
        redacted = QUERY_SECRET_RE.sub(r"\1<redacted>", redacted)
        redacted = HEADER_SECRET_RE.sub(r"\1<redacted>", redacted)
        if self.redact_paths:
            for concrete, replacement in self.path_replacements:
                if concrete:
                    redacted = redacted.replace(concrete, replacement)
        return redacted


def redact_value(value, policy=None, key=None):
    """Redact one JSON-compatible value without mutating it."""
    policy = policy or RedactionPolicy(redact_paths=False)
    if key is not None and is_sensitive_key(key):
        return "<redacted:%s>" % compact_key(key)
    if isinstance(value, dict):
        return dict((item_key, redact_value(item, policy, item_key)) for item_key, item in value.items())
    if isinstance(value, list):
        return [redact_value(item, policy) for item in value]
    if isinstance(value, str):
        return policy.redact_text(value)
    return value


def policy_from_capture_header(header):
    """Build a path redaction policy from capture environment/path metadata."""
    replacements = []
    environment = header.get("environment", {}) if isinstance(header, dict) else {}
    labels = (
        ("homeDir", "<path:home>"),
        ("repoRoot", "<path:repo>"),
        ("workspaceRoot", "<path:workspace>"),
        ("sessionsRoot", "<path:sessions>"),
    )
    for key, replacement in labels:
        value = environment.get(key)
        if isinstance(value, str) and value.startswith("/"):
            replacements.append((value, replacement))
    path_map = header.get("pathMap", {}) if isinstance(header, dict) else {}
    for placeholder, concrete in path_map.items():
        if isinstance(concrete, str) and concrete.startswith("/"):
            replacements.append((concrete, "<redacted-path:%s>" % placeholder.lstrip("$").lower()))
    return RedactionPolicy(replacements)


def redact_capture(capture, policy=None):
    """Return a redacted copy of a validated capture.

    Normalization should normally run before redaction when pathMap values are
    still needed. This function is intentionally metadata-inclusive: transport
    blocks may carry cookies or attach tokens and must not survive unchanged.
    """
    policy = policy or policy_from_capture_header(capture.get("header", {}))
    return redact_value(deep_copy(capture), policy)


def contains_sensitive_key(value):
    """Diagnostic helper used by tests and proof-bundle validation."""
    if isinstance(value, dict):
        for key, item in value.items():
            if is_sensitive_key(key) or contains_sensitive_key(item):
                return True
    elif isinstance(value, list):
        return any(contains_sensitive_key(item) for item in value)
    return False
