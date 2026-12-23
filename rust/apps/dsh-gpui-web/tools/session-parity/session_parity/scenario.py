"""Scenario JSONL loading and validation."""

import re
from pathlib import Path

from . import SCENARIO_FORMAT
from .causes import validate_written_cause
from .jsonutil import read_jsonl


class ScenarioError(ValueError):
    pass


SCENARIO_ID_RE = re.compile(r"^[a-z0-9]+(?:[.-][a-z0-9]+)*$")
COMPARABILITIES = frozenset(("comparable", "native-only", "oracle-only", "not-comparable"))
ROWS = frozenset(("list", "open", "rename", "delete", "fork", "history", "follow", "search", "projection"))
SEQ_ORDERINGS = frozenset(("strict", "canonical"))
TIMESTAMP_MODES = frozenset(("order", "presence", "off"))


def _nonempty_string(value):
    return isinstance(value, str) and bool(value.strip())


def validate_operation(operation, index, errors):
    where = "operations[%d]" % index
    if not isinstance(operation, dict):
        errors.append("%s must be an object" % where)
        return
    if not _nonempty_string(operation.get("id")):
        errors.append("%s.id must be a non-empty string" % where)
    if operation.get("kind") not in ("unary", "stream"):
        errors.append("%s.kind must be unary or stream" % where)
    endpoint = operation.get("endpoint")
    if not _nonempty_string(endpoint) or not endpoint.startswith("session/"):
        errors.append("%s.endpoint must name a session/<method> endpoint" % where)
    if not isinstance(operation.get("request"), dict):
        errors.append("%s.request must be an object" % where)
    capture = operation.get("capture", {})
    if not isinstance(capture, dict):
        errors.append("%s.capture must be an object" % where)
    elif "stopAfterItems" in capture:
        value = capture["stopAfterItems"]
        if not isinstance(value, int) or isinstance(value, bool) or value < 1:
            errors.append("%s.capture.stopAfterItems must be a positive integer" % where)
    expect = operation.get("expect", {})
    if not isinstance(expect, dict):
        errors.append("%s.expect must be an object" % where)
    elif "status" in expect and expect["status"] not in ("ok", "error"):
        errors.append("%s.expect.status must be ok or error" % where)


def validate_normalization(normalization, errors):
    if normalization is None:
        return
    if not isinstance(normalization, dict):
        errors.append("normalization must be an object")
        return
    for key in ("ids", "paths"):
        if key in normalization and not isinstance(normalization[key], bool):
            errors.append("normalization.%s must be boolean" % key)
    if "timestamps" in normalization and normalization["timestamps"] not in TIMESTAMP_MODES:
        errors.append("normalization.timestamps must be order, presence, or off")
    if "seqOrdering" in normalization and normalization["seqOrdering"] not in SEQ_ORDERINGS:
        errors.append("normalization.seqOrdering must be strict or canonical")
    if "preserveIds" in normalization:
        values = normalization["preserveIds"]
        if not isinstance(values, list) or any(not isinstance(value, str) for value in values):
            errors.append("normalization.preserveIds must be an array of strings")


def validate_proof_specs(proof, errors):
    if proof is None:
        return
    if not isinstance(proof, list):
        errors.append("proof must be an array")
        return
    names = set()
    for index, spec in enumerate(proof):
        where = "proof[%d]" % index
        if not isinstance(spec, dict):
            errors.append("%s must be an object" % where)
            continue
        for key in ("id", "hook", "path"):
            if not _nonempty_string(spec.get(key)):
                errors.append("%s.%s must be a non-empty string" % (where, key))
        if spec.get("id") in names:
            errors.append("%s.id duplicates an earlier proof artifact" % where)
        names.add(spec.get("id"))
        if "required" in spec and not isinstance(spec["required"], bool):
            errors.append("%s.required must be boolean" % where)


def validate_scenario(scenario, source="<memory>"):
    errors = []
    if not isinstance(scenario, dict):
        raise ScenarioError("%s: scenario must be an object" % source)
    if scenario.get("scenarioFormat") != SCENARIO_FORMAT:
        errors.append("scenarioFormat must be %r" % SCENARIO_FORMAT)
    scenario_id = scenario.get("id")
    if not _nonempty_string(scenario_id) or not SCENARIO_ID_RE.match(scenario_id):
        errors.append("id must be lowercase dot/dash scenario notation")
    if not _nonempty_string(scenario.get("title")):
        errors.append("title must be a non-empty string")
    if scenario.get("surface") != "sessions":
        errors.append("surface must be 'sessions' for the goal-10.6 scaffold")
    if scenario.get("row") not in ROWS:
        errors.append("row must be one of %s" % sorted(ROWS))
    comparability = scenario.get("comparability", "comparable")
    if comparability not in COMPARABILITIES:
        errors.append("comparability must be one of %s" % sorted(COMPARABILITIES))
    operations = scenario.get("operations")
    if not isinstance(operations, list) or not operations:
        errors.append("operations must be a non-empty array")
        operations = []
    names = set()
    for index, operation in enumerate(operations):
        validate_operation(operation, index, errors)
        if isinstance(operation, dict) and operation.get("id") in names:
            errors.append("operations[%d].id duplicates an earlier operation" % index)
        if isinstance(operation, dict):
            names.add(operation.get("id"))
    validate_normalization(scenario.get("normalization"), errors)
    validate_proof_specs(scenario.get("proof"), errors)
    if comparability != "comparable":
        errors.extend(validate_written_cause(scenario.get("writtenCause")))
    elif "writtenCause" in scenario:
        errors.extend(validate_written_cause(scenario.get("writtenCause")))
    if errors:
        raise ScenarioError("%s: invalid scenario %r: %s" % (source, scenario_id, "; ".join(errors)))
    return scenario


def load_scenarios(path):
    """Load a scenario JSONL file into an ordered id-to-scenario mapping."""
    scenarios = {}
    path = Path(path)
    for index, record in enumerate(read_jsonl(path), 1):
        validate_scenario(record, "%s:%d" % (path, index))
        if record["id"] in scenarios:
            raise ScenarioError("%s:%d: duplicate scenario id %r" % (path, index, record["id"]))
        scenarios[record["id"]] = record
    if not scenarios:
        raise ScenarioError("%s: no scenarios found" % path)
    return scenarios


def operation_map(scenario):
    return dict((operation["id"], operation) for operation in scenario["operations"])


def required_side(comparability):
    if comparability == "native-only":
        return "native"
    if comparability == "oracle-only":
        return "oracle"
    return None
