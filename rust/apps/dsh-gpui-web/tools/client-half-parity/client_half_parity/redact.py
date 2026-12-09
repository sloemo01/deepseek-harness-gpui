"""Redaction for client-half parity artifacts.

The normalizer redacts before hashing or comparing, so secret-shaped text is
not preserved even indirectly as the preimage of a small SHA-256 digest.  The
redactor intentionally handles JSON structures and plain logs; it does not
redact pixels inside screenshots.  Screenshot publication remains a manual
review step documented in ARTIFACT_LAYOUT.md.
"""

from __future__ import annotations

import json
import re
from pathlib import Path
from typing import Any, Optional, Union

REDACTED = "<redacted>"
REDACTION_POLICY = "client-half-parity-redaction/v1"

_BEARER_RE = re.compile(r"(?i)\b(bearer\s+)([A-Za-z0-9._~+/=-]{8,})")
_URL_SECRET_RE = re.compile(
    r"(?i)([?&](?:access_token|auth_token|api_key|apikey|token|key|password|secret|signature|session)=)[^&\s#]+"
)
_ENV_SECRET_RE = re.compile(
    r"(?im)^(\s*(?:export\s+)?[A-Z0-9_]*(?:API_KEY|ACCESS_KEY|TOKEN|SECRET|PASSWORD|COOKIE|CREDENTIAL)[A-Z0-9_]*\s*=)([^\s#]+)"
)
_INLINE_SECRET_RE = re.compile(
    r"(?i)((?:api[_-]?key|access[_-]?token|auth[_-]?token|refresh[_-]?token|client[_-]?secret|password|secret|cookie|authorization)[\"' ]*[:=][\"' ]*)(?!bearer\b)([^\s,\"'&]{6,})"
)
_TOKEN_PATTERNS = [
    re.compile(r"\bsk-[A-Za-z0-9_-]{10,}\b"),
    re.compile(r"\bghp_[A-Za-z0-9_]{20,}\b"),
    re.compile(r"\bgithub_pat_[A-Za-z0-9_]{20,}\b"),
    re.compile(r"\bxox[abprs]-[A-Za-z0-9-]{10,}\b"),
    re.compile(r"\bAKIA[0-9A-Z]{16}\b"),
    re.compile(r"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b"),
]
_USER_PATH_RES = [
    (re.compile(r"/Users/([^/\s]+)"), "/Users/<user>"),
    (re.compile(r"/home/([^/\s]+)"), "/home/<user>"),
    (re.compile(r"([A-Za-z]:\\Users\\)([^\\\s]+)"), r"\1<user>"),
]

_EXACT_SENSITIVE_KEYS = {
    "token",
    "authorization",
    "cookie",
    "cookies",
    "secret",
    "password",
    "passwd",
    "credential",
    "credentials",
    "apikey",
    "api_key",
    "accesskey",
    "access_key",
    "privatekey",
    "private_key",
    "clientsecret",
    "client_secret",
    "refreshtoken",
    "refresh_token",
    "accesstoken",
    "access_token",
    "authtoken",
    "auth_token",
    "sessionkey",
    "session_key",
}

_SENSITIVE_SUFFIXES = (
    "_token",
    "-token",
    " token",
    "_api_key",
    "-api-key",
    "_secret",
    "-secret",
    "_password",
    "-password",
    "_cookie",
    "-cookie",
    "_credential",
    "-credential",
    "_private_key",
    "-private-key",
)


def _key_is_sensitive(key: Any) -> bool:
    if not isinstance(key, str):
        return False
    lowered = key.strip().lower()
    squashed = re.sub(r"[\s_.-]+", "", lowered)
    if lowered in _EXACT_SENSITIVE_KEYS or squashed in _EXACT_SENSITIVE_KEYS:
        return True
    if lowered.endswith(_SENSITIVE_SUFFIXES):
        return True
    # Deliberately do not match the plural "tokens": diagnostics such as
    # turnUsageTokens and theme token maps are parity data, not credentials.
    return any(
        marker in squashed
        for marker in ("password", "passwd", "secret", "credential", "privatekey", "apikey", "accesstoken", "authtoken")
    )


def redact_string(text: str) -> str:
    """Redact secret-shaped content and user home paths from `text`."""

    redacted = str(text)
    redacted = _BEARER_RE.sub(lambda match: match.group(1) + REDACTED, redacted)
    redacted = _URL_SECRET_RE.sub(lambda match: match.group(1) + REDACTED, redacted)
    redacted = _ENV_SECRET_RE.sub(lambda match: match.group(1) + REDACTED, redacted)
    redacted = _INLINE_SECRET_RE.sub(lambda match: match.group(1) + REDACTED, redacted)
    for pattern in _TOKEN_PATTERNS:
        redacted = pattern.sub(REDACTED, redacted)
    for pattern, replacement in _USER_PATH_RES:
        redacted = pattern.sub(replacement, redacted)
    return redacted


def redact_json(value: Any, *, _key_context: Optional[str] = None) -> Any:
    """Return a redacted deep copy of a JSON-like value.

    Values under sensitive keys are replaced wholesale.  Other strings are
    scanned for bearer tokens, URL credentials, environment assignments,
    common token formats, and user-specific home paths.
    """

    if _key_context is not None and _key_is_sensitive(_key_context):
        return REDACTED
    if isinstance(value, dict):
        return {str(key): redact_json(item, _key_context=str(key)) for key, item in value.items()}
    if isinstance(value, list):
        return [redact_json(item) for item in value]
    if isinstance(value, tuple):
        return [redact_json(item) for item in value]
    if isinstance(value, str):
        return redact_string(value)
    return value


def redact_file(input_path: Union[str, Path], output_path: Union[str, Path]) -> str:
    """Redact a JSON artifact when possible, otherwise a UTF-8 text log.

    Returns "json" or "text" to report which conversion was applied.  The
    output parent must already exist; artifact-layout creation is the layout
    module's job.
    """

    source = Path(input_path)
    target = Path(output_path)
    raw = source.read_text(encoding="utf-8")
    try:
        parsed = json.loads(raw)
    except json.JSONDecodeError:
        target.write_text(redact_string(raw), encoding="utf-8")
        return "text"
    target.write_text(json.dumps(redact_json(parsed), indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return "json"
