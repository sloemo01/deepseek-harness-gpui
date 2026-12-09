"""Written-cause records for surfaces that cannot currently be compared."""

import re


class CauseError(ValueError):
    pass


REQUIRED_CAUSE_FIELDS = (
    "id",
    "summary",
    "cause",
    "scope",
    "oracleBehavior",
    "nativeBehavior",
    "owner",
    "createdAt",
)

CAUSE_ID_RE = re.compile(r"^[a-z0-9][a-z0-9.-]*[a-z0-9]$")
DATE_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")


def validate_written_cause(cause):
    """Return validation errors for one written-cause object.

    A written cause is not a waiver by stringly typed prose. It must state both
    behaviors, why they cannot be compared, who owns the follow-up, and where
    the evidence or decision lives.
    """
    errors = []
    if not isinstance(cause, dict):
        return ["writtenCause must be an object"]
    for field in REQUIRED_CAUSE_FIELDS:
        value = cause.get(field)
        if not isinstance(value, str) or not value.strip():
            errors.append("writtenCause.%s must be a non-empty string" % field)
    cause_id = cause.get("id")
    if isinstance(cause_id, str) and not CAUSE_ID_RE.match(cause_id):
        errors.append("writtenCause.id must use lowercase dot/dash notation")
    created = cause.get("createdAt")
    if isinstance(created, str) and not DATE_RE.match(created):
        errors.append("writtenCause.createdAt must be YYYY-MM-DD")
    scope = cause.get("scope")
    if isinstance(scope, str) and scope not in ("native-only", "oracle-only", "not-comparable", "known-mismatch"):
        errors.append("writtenCause.scope must be native-only, oracle-only, not-comparable, or known-mismatch")
    references = cause.get("references", [])
    if not isinstance(references, list) or any(not isinstance(item, str) or not item for item in references):
        errors.append("writtenCause.references must be an array of non-empty strings")
    return errors


def require_written_cause(cause):
    errors = validate_written_cause(cause)
    if errors:
        raise CauseError("; ".join(errors))
    return cause
