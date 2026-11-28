#!/usr/bin/env python3
"""Static validation for the compaction/token-accounting migration lane.

This tool intentionally performs no compilation and mutates no checkout. It scans
for migration-unit placeholders and required implementation seams, and verifies
that the numeric expectations embedded in validation-fixtures.json are internally
consistent with the TypeScript oracle's fixed token heuristic.
"""

from __future__ import annotations

import argparse
import json
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

LANE_DIR = Path(__file__).resolve().parent
DEFAULT_TARGET = Path("/Users/devin/repos/deepseek-harness-gpui")
DEFAULT_FIXTURES = LANE_DIR / "validation-fixtures.json"

PLACEHOLDER_UNITS = {
    "compaction-service": "rust/crates/compaction/compaction/src/units/u027a/mod.rs",
    "compaction-basic": "rust/crates/compaction/compaction-basic/src/units/u032a/mod.rs",
    "tool-result-pruner": "rust/crates/compaction/compaction-tool-result-pruner/src/units/u025a/mod.rs",
    "image-offload": "rust/crates/compaction/compaction-image-offload/src/units/u034a/mod.rs",
    "command-compact": "rust/crates/compaction/command-compact/src/units/u037a/mod.rs",
    "token-meter": "rust/crates/llm/token-meter/src/units/u090b/mod.rs",
    "session-core-a": "rust/crates/core/session/src/units/u023a/mod.rs",
    "session-core-b": "rust/crates/core/session/src/units/u023b/mod.rs",
    "session-core-c": "rust/crates/core/session/src/units/u023c/mod.rs",
    "agent-loop-unit": "rust/crates/core/agent-loop/src/units/u029a/mod.rs",
}

SCAN_ROOTS = (
    "rust/crates/core",
    "rust/crates/compaction",
    "rust/crates/llm/token-meter",
)

IMPLEMENTATION_MARKERS = {
    "surface-fold": ("foldSurface", "fold_surface", "SurfaceManager", "surface_manager"),
    "message-derivation": ("deriveEventMessage", "derive_event_message", "deriveMessages", "derive_messages"),
    "surface-generations": ("replaceGeneration", "replace_generation", "contentGeneration", "content_generation"),
    "tool-pairing": ("toolPairingBalanced", "tool_pairing_balanced"),
    "compaction-transaction": ("compactSurfaceRegion", "compact_surface_region"),
    "tool-result-pruner": ("ToolResultPruner", "tool_result_pruner", "PRUNE_MARKER", "prune_marker"),
    "image-offload-projection": ("imageOffloadProjection", "image_offload_projection", "offloadMessageImages", "offload_message_images"),
    "token-estimator": ("estimateMessage", "estimate_message", "CHARS_PER_TOKEN", "chars_per_token"),
    "pre-step-hook": ("agent/pre-step", "pre_step"),
    "request-error-hook": ("agent/request-error", "request_error"),
    "runtime-context": ("runtime-context", "runtime_context"),
}


def utf16_len(text: str) -> int:
    return len(text.encode("utf-16-le", errors="surrogatepass")) // 2


def ceil_div(value: int, divisor: int) -> int:
    return (value + divisor - 1) // divisor


def estimate_text(text: str) -> int:
    return ceil_div(utf16_len(text), 4) + 4


def estimate_blocks(blocks: list[dict[str, Any]]) -> int:
    total = 0
    for block in blocks:
        kind = block.get("type")
        if kind in {"text", "reasoning"}:
            total += estimate_text(str(block.get("text", "")))
        elif kind == "tool-call":
            total += ceil_div(utf16_len(str(block.get("name", ""))), 4)
            total += ceil_div(utf16_len(str(block.get("arguments", ""))), 4)
            total += 4
        else:
            clone = dict(block)
            if kind == "image":
                clone.pop("offloaded", None)
            encoded = json.dumps(clone, separators=(",", ":"), ensure_ascii=False)
            total += 4 + ceil_div(utf16_len(encoded), 4)
    return total


def estimate_message(message: dict[str, Any]) -> int:
    content = message.get("content", [])
    if message.get("role") == "system":
        chars = 0
        for block in content:
            text = str(block.get("text", "")).strip() if block.get("type") == "text" else json.dumps(block, separators=(",", ":"), ensure_ascii=False)
            if not text:
                continue
            if chars:
                chars += 2
            chars += utf16_len(text)
        return 0 if chars == 0 else ceil_div(chars, 4) + 4
    return estimate_blocks(content) + 4


def scan_texts(target: Path) -> tuple[dict[str, str], list[str]]:
    texts: dict[str, str] = {}
    errors: list[str] = []
    for root in SCAN_ROOTS:
        base = target / root
        if not base.exists():
            errors.append(f"missing scan root {root}")
            continue
        for path in base.rglob("*.rs"):
            try:
                texts[str(path.relative_to(target))] = path.read_text(encoding="utf-8")
            except UnicodeDecodeError:
                errors.append(f"non-UTF8 Rust source {path.relative_to(target)}")
    return texts, errors


def check_placeholders(target: Path) -> list[dict[str, Any]]:
    checks = []
    for name, relative in PLACEHOLDER_UNITS.items():
        path = target / relative
        if not path.exists():
            status = "gap"
            detail = "missing migration unit file"
        else:
            text = path.read_text(encoding="utf-8")
            is_placeholder = "Replace this placeholder with the Rust implementation owned by this unit." in text
            status = "gap" if is_placeholder else "ok"
            detail = "placeholder implementation" if is_placeholder else "unit no longer has the generated placeholder marker"
        checks.append({
            "id": f"placeholder:{name}",
            "status": status,
            "path": relative,
            "detail": detail,
        })
    return checks


def check_markers(texts: dict[str, str]) -> list[dict[str, Any]]:
    combined = "\n".join(texts.values())
    checks = []
    for name, alternatives in IMPLEMENTATION_MARKERS.items():
        found = [marker for marker in alternatives if marker in combined]
        checks.append({
            "id": f"marker:{name}",
            "status": "ok" if found else "gap",
            "matched": found,
            "scan_roots": list(SCAN_ROOTS),
        })
    contracts = texts.get("rust/crates/core/agent-loop/src/contracts.rs", "")
    has_image = "Image" in contracts
    has_file = "File" in contracts
    checks.append({
        "id": "content-vocabulary:image-file",
        "status": "ok" if has_image and has_file else "gap",
        "path": "rust/crates/core/agent-loop/src/contracts.rs",
        "detail": "Image/File-like names present" if has_image and has_file else "agent-loop ContentBlock scan does not show Image and File support",
    })
    memory_terms = [term for term in ("memory pressure", "memory_pressure", "MemoryPressure") if term in combined]
    checks.append({
        "id": "memory-pressure-coupling",
        "status": "ok" if not memory_terms else "fail",
        "matched": memory_terms,
        "detail": "no OS/heap memory-pressure compaction coupling found; oracle pressure is token pressure" if not memory_terms else "memory-pressure terms require parity review because the TypeScript oracle has no such compaction trigger",
    })
    return checks


def fixture_by_id(fixtures: dict[str, Any], fixture_id: str) -> dict[str, Any]:
    for fixture in fixtures["fixtures"]:
        if fixture["id"] == fixture_id:
            return fixture
    raise KeyError(f"missing fixture {fixture_id}")


def numeric_fixture_checks(fixtures: dict[str, Any]) -> list[dict[str, Any]]:
    checks: list[dict[str, Any]] = []

    def record(fixture_id: str, field: str, actual: int, expected: int) -> None:
        checks.append({
            "id": f"fixture-arithmetic:{fixture_id}:{field}",
            "status": "ok" if actual == expected else "fail",
            "actual": actual,
            "expected": expected,
        })

    f01 = fixture_by_id(fixtures, "F01")
    actual = estimate_message(f01["input"]["message"])
    record("F01", "estimateMessage", actual, f01["expected"]["estimateMessage"])

    f02 = fixture_by_id(fixtures, "F02")
    actual = estimate_message(f02["input"]["message"])
    record("F02", "estimateMessage", actual, f02["expected"]["estimateMessage"])

    f03 = fixture_by_id(fixtures, "F03")
    actual = estimate_message(f03["input"]["message"])
    record("F03", "estimateMessage", actual, f03["expected"]["estimateMessage"])

    f04 = fixture_by_id(fixtures, "F04")
    text = f04["input"]["text"]
    record("F04", "utf8_bytes", len(text.encode("utf-8")), f04["expected"]["utf8_bytes"])
    record("F04", "utf16_code_units", utf16_len(text), f04["expected"]["utf16_code_units"])
    record("F04", "unicode_code_points", len(text), f04["expected"]["unicode_code_points"])
    record("F04", "single_user_message_estimate", estimate_message({"role": "user", "content": [{"type": "text", "text": text}]}), f04["expected"]["estimateMessage_for_single_text_user_message"])

    f05 = fixture_by_id(fixtures, "F05")
    events = f05["input"]["events"]
    first = estimate_message(events[0]["data"])
    second = estimate_message(events[1]["data"]["message"])
    replacement = estimate_message(events[3]["data"])
    record("F05", "first_user_tokens", first, 9)
    record("F05", "assistant_tokens", second, 10)
    record("F05", "replacement_tokens", replacement, 9)
    record("F05", "shadowed_sum", first + second, events[2]["data"]["shadowedTokenCount"])
    record("F05", "replacement_delta", replacement - events[2]["data"]["shadowedTokenCount"], f05["expected"]["replacement_delta_tokens"])

    marker = fixtures["oracle_constants"]["prune_marker"]
    record("constants", "prune_marker_code_points", len(marker), fixtures["oracle_constants"]["prune_marker_code_points"])

    f09 = fixture_by_id(fixtures, "F09")
    generated = f09["input"]["text_generator"]["repeat"] * f09["input"]["text_generator"]["code_points"]
    pruned = generated[:4096] + marker + generated[-1024:]
    record("F09", "measureContent_before", len(generated), f09["expected"]["measureContent_before"])
    record("F09", "measureContent_after", len(pruned), f09["expected"]["measureContent_after"])
    before_msg = {"role": "tool", "content": [{"type": "text", "text": generated}]}
    after_msg = {"role": "tool", "content": [{"type": "text", "text": pruned}]}
    before_tokens = estimate_message(before_msg)
    after_tokens = estimate_message(after_msg)
    record("F09", "estimateMessage_before", before_tokens, f09["expected"]["estimateMessage_before"])
    record("F09", "estimateMessage_after", after_tokens, f09["expected"]["estimateMessage_after"])
    record("F09", "surface_delta_tokens", after_tokens - before_tokens, f09["expected"]["surface_delta_tokens"])

    f10 = fixture_by_id(fixtures, "F10")
    text = f10["input"]["text"]
    pruned_unicode = text[:1] + marker + text[-1:]
    record("F10", "measureContent_before", len(text), f10["expected"]["measureContent_before"])
    record("F10", "measureContent_after", len(pruned_unicode), f10["expected"]["measureContent_after"])
    record("F10", "utf16_units_before", utf16_len(text), f10["expected"]["utf16_units_before"])
    record("F10", "utf16_units_after", utf16_len(pruned_unicode), f10["expected"]["utf16_units_after"])
    before_tokens = estimate_message({"role": "tool", "content": [{"type": "text", "text": text}]})
    after_tokens = estimate_message({"role": "tool", "content": [{"type": "text", "text": pruned_unicode}]})
    record("F10", "estimateMessage_before", before_tokens, f10["expected"]["estimateMessage_before"])
    record("F10", "estimateMessage_after", after_tokens, f10["expected"]["estimateMessage_after"])

    f12 = fixture_by_id(fixtures, "F12")
    placeholder = f12["expected"]["placeholder_text"]
    placeholder_tokens = estimate_text(placeholder)
    record("F12", "placeholder_length", len(placeholder), 217)
    record("F12", "placeholder_tokens", placeholder_tokens, f12["expected"]["placeholder_text_tokens_including_block_overhead"])
    image = dict(f12["input"]["image_block"])
    image.pop("offloaded", None)
    image_structural = estimate_blocks([image])
    record("F12", "image_structural", image_structural, f12["expected"]["image_structural_heuristic_without_role"])
    heuristic = image_structural + 4
    route = heuristic - image_structural + placeholder_tokens
    record("F12", "single_image_user_node_heuristic", heuristic, f12["expected"]["single_image_user_node_heuristic_tokens"])
    record("F12", "single_image_user_node_route", route, f12["expected"]["single_image_user_node_route_tokens_with_offload"])

    return checks


def build_report(target: Path, fixtures_path: Path) -> dict[str, Any]:
    fixtures = json.loads(fixtures_path.read_text(encoding="utf-8"))
    texts, scan_errors = scan_texts(target)
    checks = check_placeholders(target) + check_markers(texts) + numeric_fixture_checks(fixtures)
    for error in scan_errors:
        checks.append({"id": "scan-error", "status": "fail", "detail": error})
    failing = [check for check in checks if check["status"] == "fail"]
    gaps = [check for check in checks if check["status"] == "gap"]
    return {
        "schema": "dsh-vm3-compaction-static-validation/v1",
        "generated_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "target": str(target),
        "fixtures": str(fixtures_path),
        "compilation_performed": False,
        "target_readiness": "blocked" if failing or gaps else "ready-for-fixture-execution",
        "counts": {
            "ok": sum(1 for check in checks if check["status"] == "ok"),
            "gap": len(gaps),
            "fail": len(failing),
        },
        "checks": checks,
    }


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", type=Path, default=DEFAULT_TARGET, help="read-only Rust/GPUI checkout")
    parser.add_argument("--fixtures", type=Path, default=DEFAULT_FIXTURES, help="fixture JSON to verify")
    parser.add_argument("--output", type=Path, help="write report JSON instead of printing only")
    args = parser.parse_args(argv)

    report = build_report(args.target, args.fixtures)
    encoded = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.output is not None:
        args.output.write_text(encoded, encoding="utf-8")
    else:
        sys.stdout.write(encoded)
    return 1 if report["counts"]["fail"] else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
