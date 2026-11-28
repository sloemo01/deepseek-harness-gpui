#!/usr/bin/env python3
"""Live NVIDIA NIM OpenAI-compatible chat-completions validation harness.

Stdlib only. Reads nim-validation-plan.json beside this file. The API key is
read from NVIDIA_NIM_API_KEY (or --api-key-env) and is never printed or written
to reports. Positive scenarios are live network checks; probe scenarios record
provider behavior that is not guaranteed by the retrieved NVIDIA schema.
"""

import argparse
import codecs
import copy
import json
import os
import socket
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

EXPECTED_BASE_URL = "https://integrate.api.nvidia.com/v1"
EXPECTED_MODEL = "mistralai/mistral-large-4-1t-a52b"
INVALID_PROBE_TOKEN = "dsh-nim-validation-deliberately-invalid-key"
USER_AGENT = "dsh-nim-ai-behavior-harness/1"


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


OPENER = urllib.request.build_opener(NoRedirect)


def utc_now():
    return datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")


def load_plan(path):
    with open(path, "r", encoding="utf-8") as handle:
        plan = json.load(handle)
    target = plan.get("target", {})
    if target.get("base_url") != EXPECTED_BASE_URL:
        raise ValueError("plan target base_url does not match the fixed validation target")
    if target.get("model") != EXPECTED_MODEL:
        raise ValueError("plan target model does not match the fixed validation target")
    return plan


def redact(value, secrets):
    secret_values = [secret for secret in secrets if secret]
    if isinstance(value, str):
        redacted = value
        for secret in secret_values:
            redacted = redacted.replace(secret, "<redacted>")
        return redacted
    if isinstance(value, list):
        return [redact(item, secrets) for item in value]
    if isinstance(value, dict):
        return {key: redact(item, secrets) for key, item in value.items()}
    return value


def check(checks, check_id, passed, detail=""):
    checks.append({
        "id": check_id,
        "passed": bool(passed),
        "detail": str(detail)[:300],
    })


class SSEParser:
    """Small data-oriented SSE parser; records non-data fields as violations."""

    def __init__(self):
        self.buffer = ""
        self.data_lines = []
        self.violations = []

    def feed(self, text):
        self.buffer += text
        events = []
        while True:
            newline_positions = [pos for pos in (self.buffer.find("\n"), self.buffer.find("\r")) if pos >= 0]
            if not newline_positions:
                break
            pos = min(newline_positions)
            line = self.buffer[:pos]
            skip = 1
            if self.buffer[pos:pos + 2] == "\r\n":
                skip = 2
            self.buffer = self.buffer[pos + skip:]
            event = self._line(line)
            if event is not None:
                events.append(event)
        return events

    def finish(self, text):
        events = []
        if text:
            events.extend(self.feed(text))
        if self.buffer:
            event = self._line(self.buffer)
            self.buffer = ""
            if event is not None:
                events.append(event)
        if self.data_lines:
            events.append("\n".join(self.data_lines))
            self.data_lines = []
        return events

    def _line(self, line):
        if line == "":
            if not self.data_lines:
                return None
            data = "\n".join(self.data_lines)
            self.data_lines = []
            return data
        if line.startswith(":"):
            return None
        if line.startswith("data:"):
            data = line[5:]
            if data.startswith(" "):
                data = data[1:]
            self.data_lines.append(data)
            return None
        self.violations.append(line[:120])
        return None


def request_headers(key, auth_mode):
    headers = {
        "Accept": "text/event-stream",
        "Content-Type": "application/json",
        "User-Agent": USER_AGENT,
    }
    if auth_mode == "valid":
        headers["Authorization"] = "Bearer " + key
    elif auth_mode == "invalid":
        headers["Authorization"] = "Bearer " + INVALID_PROBE_TOKEN
    return headers


def open_post(url, payload, key, auth_mode, timeout):
    body = json.dumps(payload, separators=(",", ":")).encode("utf-8")
    request = urllib.request.Request(
        url,
        data=body,
        headers=request_headers(key, auth_mode),
        method="POST",
    )
    return OPENER.open(request, timeout=timeout)


def error_shape(exc):
    status = getattr(exc, "code", None)
    error_code = None
    error_type = None
    try:
        body = exc.read(65536)
        envelope = json.loads(body.decode("utf-8", "replace"))
        error = envelope.get("error") if isinstance(envelope, dict) else None
        if isinstance(error, dict):
            if isinstance(error.get("code"), (str, int)):
                error_code = str(error.get("code"))[:80]
            if isinstance(error.get("type"), str):
                error_type = error.get("type")[:80]
        elif isinstance(error, str):
            error_type = error[:80]
    except Exception:
        pass
    return status, error_code, error_type


def read_sse_events(response, timeout_seconds):
    parser = SSEParser()
    decoder = codecs.getincrementaldecoder("utf-8")()
    events = []
    deadline = time.monotonic() + timeout_seconds
    timed_out = False
    transport_error = None
    try:
        while time.monotonic() < deadline:
            try:
                if hasattr(response, "read1"):
                    chunk = response.read1(4096)
                else:
                    chunk = response.read(4096)
            except (socket.timeout, TimeoutError):
                timed_out = True
                break
            except OSError as error:
                transport_error = type(error).__name__
                break
            if not chunk:
                break
            events.extend(parser.feed(decoder.decode(chunk)))
        events.extend(parser.finish(decoder.decode(b"", final=True)))
    finally:
        response.close()
    return events, parser.violations, timed_out, transport_error


def analyze_events(events):
    analysis = {
        "event_count": len(events),
        "chunk_count": 0,
        "invalid_json_count": 0,
        "error_frame_count": 0,
        "done_seen": False,
        "frames_after_done": 0,
        "nonzero_choice_count": 0,
        "content_parts": [],
        "content_positions": [],
        "reasoning_parts": [],
        "reasoning_positions": [],
        "finish_reasons": [],
        "usage_seen": False,
        "usage": None,
        "tools": {},
        "tool_name_conflicts": 0,
    }
    done_position = None
    for position, data in enumerate(events):
        if data == "[DONE]":
            analysis["done_seen"] = True
            if done_position is None:
                done_position = position
            continue
        try:
            chunk = json.loads(data)
        except Exception:
            analysis["invalid_json_count"] += 1
            continue
        analysis["chunk_count"] += 1
        if isinstance(chunk, dict) and chunk.get("error"):
            analysis["error_frame_count"] += 1
        if isinstance(chunk, dict) and isinstance(chunk.get("usage"), dict):
            analysis["usage_seen"] = True
            analysis["usage"] = {
                "prompt_tokens": chunk["usage"].get("prompt_tokens"),
                "completion_tokens": chunk["usage"].get("completion_tokens"),
                "total_tokens": chunk["usage"].get("total_tokens"),
            }
        choices = chunk.get("choices") if isinstance(chunk, dict) else None
        if not isinstance(choices, list):
            continue
        for choice in choices:
            if not isinstance(choice, dict):
                continue
            if choice.get("index") != 0:
                analysis["nonzero_choice_count"] += 1
            if isinstance(choice.get("usage"), dict):
                analysis["usage_seen"] = True
                analysis["usage"] = {
                    "prompt_tokens": choice["usage"].get("prompt_tokens"),
                    "completion_tokens": choice["usage"].get("completion_tokens"),
                    "total_tokens": choice["usage"].get("total_tokens"),
                }
            delta = choice.get("delta")
            if not isinstance(delta, dict):
                delta = {}
            content = delta.get("content")
            if isinstance(content, str) and content:
                analysis["content_parts"].append(content)
                analysis["content_positions"].append(position)
            for field in ("reasoning_content", "reasoning", "reasoning_text"):
                reasoning = delta.get(field)
                if isinstance(reasoning, str) and reasoning:
                    analysis["reasoning_parts"].append(reasoning)
                    analysis["reasoning_positions"].append(position)
                    break
            tool_calls = delta.get("tool_calls")
            if isinstance(tool_calls, list):
                for tool in tool_calls:
                    if not isinstance(tool, dict):
                        continue
                    index = tool.get("index", 0)
                    if not isinstance(index, int):
                        index = 0
                    part = analysis["tools"].setdefault(index, {"id": "", "name": "", "arguments": "", "fragments": 0})
                    part["fragments"] += 1
                    tool_id = tool.get("id")
                    if isinstance(tool_id, str) and tool_id:
                        if not part["id"]:
                            part["id"] = tool_id
                        elif part["id"] != tool_id:
                            analysis["tool_name_conflicts"] += 1
                    function = tool.get("function")
                    if isinstance(function, dict):
                        name = function.get("name")
                        if isinstance(name, str) and name:
                            if not part["name"]:
                                part["name"] = name
                            elif part["name"] != name:
                                analysis["tool_name_conflicts"] += 1
                        arguments = function.get("arguments")
                        if isinstance(arguments, str):
                            part["arguments"] += arguments
            finish_reason = choice.get("finish_reason")
            if isinstance(finish_reason, str) and finish_reason:
                analysis["finish_reasons"].append(finish_reason)
    if done_position is not None:
        analysis["frames_after_done"] = max(0, len(events) - done_position - 1)
    analysis["content"] = "".join(analysis["content_parts"])
    analysis["reasoning"] = "".join(analysis["reasoning_parts"])
    return analysis


def common_stream_checks(checks, analysis, violations, timed_out, transport_error):
    check(checks, "sse-data-only", not violations, "non-data SSE fields: %d" % len(violations))
    check(checks, "sse-no-transport-timeout", not timed_out, "timed_out=%s" % timed_out)
    check(checks, "sse-no-transport-error", transport_error is None, transport_error or "")
    check(checks, "json-frames-valid", analysis["invalid_json_count"] == 0, "invalid=%d" % analysis["invalid_json_count"])
    check(checks, "no-in-band-error", analysis["error_frame_count"] == 0, "errors=%d" % analysis["error_frame_count"])
    check(checks, "single-choice-index-zero", analysis["nonzero_choice_count"] == 0, "nonzero=%d" % analysis["nonzero_choice_count"])
    check(checks, "done-observed", analysis["done_seen"], "done=%s" % analysis["done_seen"])
    check(checks, "no-frames-after-done", analysis["frames_after_done"] == 0, "after=%d" % analysis["frames_after_done"])
    check(checks, "exactly-one-finish", len(analysis["finish_reasons"]) == 1, "finishes=%r" % analysis["finish_reasons"])


def stream_observations(analysis):
    tools = []
    for index in sorted(analysis["tools"]):
        part = analysis["tools"][index]
        tools.append({
            "index": index,
            "id_present": bool(part["id"]),
            "name": part["name"],
            "arguments_length": len(part["arguments"]),
            "fragments": part["fragments"],
        })
    return {
        "event_count": analysis["event_count"],
        "chunk_count": analysis["chunk_count"],
        "content_length": len(analysis["content"]),
        "content_preview": analysis["content"][:120],
        "reasoning_length": len(analysis["reasoning"]),
        "finish_reasons": analysis["finish_reasons"],
        "usage_seen": analysis["usage_seen"],
        "usage": analysis["usage"],
        "tools": tools,
    }


def run_stream_scenario(scenario, url, key, timeout):
    checks = []
    observations = {}
    started = time.monotonic()
    auth_mode = scenario.get("auth_mode", "valid")
    payload = copy.deepcopy(scenario["payload"])
    http_status = None
    error_code = None
    error_type = None
    try:
        response = open_post(url, payload, key, auth_mode, timeout)
    except urllib.error.HTTPError as error:
        http_status, error_code, error_type = error_shape(error)
        if scenario["id"] == "stream-options-usage-probe" and http_status in (400, 422):
            check(checks, "stream-options-rejection-is-supported-probe-outcome", True, "status=%s" % http_status)
        else:
            check(checks, "http-status-200", False, "status=%s" % http_status)
        return result_payload(scenario, checks, observations, started, http_status, error_code, error_type)
    except Exception as error:
        check(checks, "http-open", False, type(error).__name__)
        return result_payload(scenario, checks, observations, started, http_status, error_code, error_type)

    http_status = getattr(response, "status", response.getcode())
    content_type = response.headers.get_content_type() if response.headers else "unknown"
    check(checks, "http-status-200", http_status == 200, "status=%s" % http_status)
    check(checks, "content-type-event-stream", content_type == "text/event-stream", content_type)
    events, violations, timed_out, transport_error = read_sse_events(response, timeout)
    analysis = analyze_events(events)
    observations.update(stream_observations(analysis))
    observations["sse_non_data_field_count"] = len(violations)
    common_stream_checks(checks, analysis, violations, timed_out, transport_error)

    scenario_id = scenario["id"]
    if scenario_id in ("text-stream-basic", "usage-default-probe", "stream-options-usage-probe"):
        check(checks, "content-nonempty", bool(analysis["content"]), "length=%d" % len(analysis["content"]))
        if scenario_id == "text-stream-basic":
            check(checks, "sentinel-exact", analysis["content"].strip() == "NIM_OK", "content=%r" % analysis["content"].strip()[:80])
            check(checks, "finish-stop", analysis["finish_reasons"] == ["stop"], "finishes=%r" % analysis["finish_reasons"])
        if scenario_id == "usage-default-probe":
            check(checks, "usage-observation-recorded", True, "usage_seen=%s" % analysis["usage_seen"])
        if scenario_id == "stream-options-usage-probe":
            check(checks, "stream-options-accepted-and-usage-recorded", True, "usage_seen=%s" % analysis["usage_seen"])
    elif scenario_id == "reasoning-stream-high":
        check(checks, "reasoning-nonempty", bool(analysis["reasoning"]), "length=%d" % len(analysis["reasoning"]))
        check(checks, "content-nonempty", bool(analysis["content"]), "length=%d" % len(analysis["content"]))
        reasoning_first = bool(analysis["reasoning_positions"] and analysis["content_positions"]) and max(analysis["reasoning_positions"]) < min(analysis["content_positions"])
        check(checks, "reasoning-precedes-content", reasoning_first, "last_reasoning=%r first_content=%r" % (
            max(analysis["reasoning_positions"]) if analysis["reasoning_positions"] else None,
            min(analysis["content_positions"]) if analysis["content_positions"] else None,
        ))
        check(checks, "finish-stop", analysis["finish_reasons"] == ["stop"], "finishes=%r" % analysis["finish_reasons"])
    elif scenario_id == "tool-call-stream":
        tool = analysis["tools"].get(0)
        check(checks, "tool-index-zero-present", tool is not None and tool["fragments"] > 0, "tools=%r" % sorted(analysis["tools"]))
        if tool is None:
            tool = {"id": "", "name": "", "arguments": "", "fragments": 0}
        check(checks, "tool-id-nonempty", bool(tool["id"]), "")
        check(checks, "tool-name", tool["name"] == "get_current_weather", tool["name"])
        arguments_valid = False
        location_nonempty = False
        try:
            arguments = json.loads(tool["arguments"])
            arguments_valid = isinstance(arguments, dict)
            location_nonempty = arguments_valid and isinstance(arguments.get("location"), str) and bool(arguments["location"].strip())
        except Exception:
            pass
        check(checks, "tool-arguments-json-object", arguments_valid, "length=%d" % len(tool["arguments"]))
        check(checks, "tool-location-nonempty", location_nonempty, "")
        check(checks, "finish-tool-calls", analysis["finish_reasons"] == ["tool_calls"], "finishes=%r" % analysis["finish_reasons"])
    elif scenario_id == "length-small-budget":
        check(checks, "finish-length", analysis["finish_reasons"] == ["length"], "finishes=%r" % analysis["finish_reasons"])
    return result_payload(scenario, checks, observations, started, http_status, error_code, error_type)


def run_error_scenario(scenario, url, key, timeout):
    checks = []
    observations = {}
    started = time.monotonic()
    payload = copy.deepcopy(scenario["payload"])
    auth_mode = scenario.get("auth_mode", "valid")
    default_expected = {
        "auth-missing": {401},
        "auth-invalid": {401, 403},
        "malformed-missing-messages": {400, 422},
        "invalid-model-probe": {400, 404, 422},
    }
    if "expected_http_statuses" in scenario:
        expected = set(scenario["expected_http_statuses"])
    else:
        expected = set(default_expected[scenario["id"]])
    http_status = None
    error_code = None
    error_type = None
    try:
        response = open_post(url, payload, key, auth_mode, timeout)
        http_status = getattr(response, "status", response.getcode())
        response.close()
    except urllib.error.HTTPError as error:
        http_status, error_code, error_type = error_shape(error)
    except Exception as error:
        check(checks, "http-request-completed", False, type(error).__name__)
        return result_payload(scenario, checks, observations, started, http_status, error_code, error_type)
    observations["expected_statuses"] = sorted(expected)
    check(checks, "expected-error-status", http_status in expected, "status=%s expected=%s" % (http_status, sorted(expected)))
    check(checks, "no-raw-provider-body-in-report", True, "only status/code/type are reported")
    return result_payload(scenario, checks, observations, started, http_status, error_code, error_type)


def run_cancellation_scenario(scenario, url, key, timeout):
    checks = []
    observations = {}
    started = time.monotonic()
    payload = copy.deepcopy(scenario["payload"])
    http_status = None
    try:
        response = open_post(url, payload, key, "valid", timeout)
    except urllib.error.HTTPError as error:
        http_status, error_code, error_type = error_shape(error)
        check(checks, "http-status-200", False, "status=%s" % http_status)
        return result_payload(scenario, checks, observations, started, http_status, error_code, error_type)
    except Exception as error:
        check(checks, "http-open", False, type(error).__name__)
        return result_payload(scenario, checks, observations, started, http_status, None, None)

    http_status = getattr(response, "status", response.getcode())
    check(checks, "http-status-200", http_status == 200, "status=%s" % http_status)
    parser = SSEParser()
    decoder = codecs.getincrementaldecoder("utf-8")()
    first_output_seen = False
    close_start = None
    close_elapsed = None
    deadline = time.monotonic() + min(timeout, 10)
    events_seen = 0
    try:
        while time.monotonic() < deadline and not first_output_seen:
            try:
                chunk = response.read1(1024) if hasattr(response, "read1") else response.read(1024)
            except (socket.timeout, TimeoutError):
                break
            if not chunk:
                break
            for data in parser.feed(decoder.decode(chunk)):
                events_seen += 1
                if data == "[DONE]":
                    continue
                try:
                    frame = json.loads(data)
                except Exception:
                    continue
                for choice in frame.get("choices") or []:
                    delta = choice.get("delta") if isinstance(choice, dict) else None
                    if isinstance(delta, dict) and (
                        isinstance(delta.get("content"), str) and delta["content"]
                        or any(isinstance(delta.get(field), str) and delta[field] for field in ("reasoning_content", "reasoning", "reasoning_text"))
                    ):
                        first_output_seen = True
                        close_start = time.monotonic()
                        break
                if first_output_seen:
                    break
    finally:
        if close_start is None:
            close_start = time.monotonic()
        response.close()
        close_elapsed = time.monotonic() - close_start
    observations["events_seen_before_close"] = events_seen
    observations["close_elapsed_ms"] = int(close_elapsed * 1000)
    check(checks, "first-output-before-close", first_output_seen, "events=%d" % events_seen)
    check(checks, "close-prompt", close_elapsed < 2.0, "close_elapsed_ms=%d" % int(close_elapsed * 1000))
    check(checks, "no-done-wait-after-close", True, "harness closed without consuming [DONE]")
    return result_payload(scenario, checks, observations, started, http_status, None, None)


def result_payload(scenario, checks, observations, started, http_status, error_code, error_type):
    failed = [item["id"] for item in checks if not item["passed"]]
    return {
        "type": "scenario-result",
        "schema_version": 1,
        "scenario": scenario["id"],
        "severity": scenario.get("severity", "required"),
        "status": "pass" if not failed else "fail",
        "completed_at": utc_now(),
        "duration_ms": int((time.monotonic() - started) * 1000),
        "http_status": http_status,
        "provider_error_code": error_code,
        "provider_error_type": error_type,
        "failed_checks": failed,
        "checks": checks,
        "observations": observations,
    }


def selected_scenarios(plan, names, include_probes):
    scenarios = plan.get("scenarios", [])
    if names:
        wanted = set(names)
        missing = sorted(wanted - {scenario["id"] for scenario in scenarios})
        if missing:
            raise ValueError("unknown scenario ids: " + ",".join(missing))
        return [scenario for scenario in scenarios if scenario["id"] in wanted]
    return [scenario for scenario in scenarios if include_probes or scenario.get("severity") != "probe"]


def main(argv):
    parser = argparse.ArgumentParser(description="Validate NVIDIA NIM OpenAI-compatible streaming behavior without exposing credentials.")
    parser.add_argument("--plan", default=str(Path(__file__).with_name("nim-validation-plan.json")), help="path to nim-validation-plan.json")
    parser.add_argument("--api-key-env", default="NVIDIA_NIM_API_KEY", help="environment variable containing the NVIDIA NIM key")
    parser.add_argument("--timeout", type=float, default=30.0, help="per-request/network timeout in seconds")
    parser.add_argument("--scenario", action="append", default=[], help="scenario id to run; repeat or comma-separate")
    parser.add_argument("--include-probes", action="store_true", help="include probe scenarios when no explicit scenario is selected")
    parser.add_argument("--output", help="optional JSONL output path; results are always printed to stdout")
    parser.add_argument("--list", action="store_true", help="list scenario ids as JSON and exit")
    args = parser.parse_args(argv)

    try:
        plan = load_plan(args.plan)
    except Exception as error:
        print(json.dumps({"type": "config-error", "status": "error", "detail": str(error)}, sort_keys=True))
        return 2

    scenarios = plan.get("scenarios", [])
    if args.list:
        print(json.dumps({"type": "scenario-list", "scenarios": [scenario["id"] for scenario in scenarios]}, sort_keys=True))
        return 0

    names = []
    for item in args.scenario:
        names.extend(part for part in item.split(",") if part)
    try:
        scenarios = selected_scenarios(plan, names, args.include_probes)
    except ValueError as error:
        print(json.dumps({"type": "config-error", "status": "error", "detail": str(error)}, sort_keys=True))
        return 2

    key = os.environ.get(args.api_key_env, "")
    needs_key = any(scenario.get("requires_api_key") for scenario in scenarios)
    if needs_key and not key.strip():
        print(json.dumps({
            "type": "config-error",
            "status": "error",
            "detail": "environment variable %s is unset or empty; set it outside the report and retry" % args.api_key_env,
        }, sort_keys=True))
        return 2

    url = urllib.request.urljoin(plan["target"]["base_url"].rstrip("/") + "/", "chat/completions")
    secrets = [key, INVALID_PROBE_TOKEN]
    results = []
    output_handle = open(args.output, "w", encoding="utf-8") if args.output else None
    try:
        for scenario in scenarios:
            if scenario.get("kind") == "stream":
                result = run_stream_scenario(scenario, url, key, args.timeout)
            elif scenario.get("kind") == "error":
                result = run_error_scenario(scenario, url, key, args.timeout)
            elif scenario.get("kind") == "cancellation":
                result = run_cancellation_scenario(scenario, url, key, args.timeout)
            else:
                result = {
                    "type": "scenario-result",
                    "scenario": scenario.get("id"),
                    "status": "fail",
                    "failed_checks": ["known-scenario-kind"],
                    "checks": [{"id": "known-scenario-kind", "passed": False, "detail": scenario.get("kind")}],
                    "observations": {},
                }
            result = redact(result, secrets)
            results.append(result)
            line = json.dumps(result, ensure_ascii=False, sort_keys=True)
            print(line)
            if output_handle:
                output_handle.write(line + "\n")
    finally:
        if output_handle:
            output_handle.close()

    required = [result for result in results if result.get("severity") == "required"]
    probes = [result for result in results if result.get("severity") == "probe"]
    required_failed = sum(1 for result in required if result.get("status") != "pass")
    probe_failed = sum(1 for result in probes if result.get("status") != "pass")
    summary = {
        "type": "summary",
        "schema_version": 1,
        "status": "pass" if required_failed == 0 else "fail",
        "required_total": len(required),
        "required_failed": required_failed,
        "probe_total": len(probes),
        "probe_failed_or_mismatched": probe_failed,
        "note": "probe failures do not affect the process exit status; inspect their observations",
    }
    line = json.dumps(summary, ensure_ascii=False, sort_keys=True)
    print(line)
    if args.output:
        with open(args.output, "a", encoding="utf-8") as handle:
            handle.write(line + "\n")
    return 0 if required_failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
