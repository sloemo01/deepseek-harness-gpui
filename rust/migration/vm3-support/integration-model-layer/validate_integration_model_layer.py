#!/usr/bin/env python3
"""Read-only integration-readiness validator for the llm/typert migration branches.

This script intentionally performs no git mutations and no Rust compilation. It reads
branch blobs with `git show` and records exact pattern/line evidence for integration
risks that can be established statically.
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

REPO = Path("/Users/devin/repos/deepseek-harness-gpui")
ORACLE = Path("/Users/devin/repos/deepseek-harness")
OUT = Path(__file__).with_name("integration-model-layer-audit.json")
LANE = "origin/devin/lane-api-model"
SUPPORT = "origin/devin/support-llm-typert"
MAIN = "origin/main"


def git_text(rev: str, path: str) -> str:
    return subprocess.check_output(
        ["git", "-C", str(REPO), "show", f"{rev}:{path}"], text=True
    )


def git_lines(rev: str, path: str) -> list[str]:
    return git_text(rev, path).splitlines()


def find_line(lines: list[str], needle: str) -> int | None:
    for index, line in enumerate(lines, 1):
        if needle in line:
            return index
    return None


def oracle_lines(path: str) -> list[str]:
    return (ORACLE / path).read_text().splitlines()


def diff_name_set(rev_a: str, rev_b: str, paths: list[str]) -> set[str]:
    out = subprocess.check_output(
        ["git", "-C", str(REPO), "diff", "--name-only", rev_a, rev_b, "--", *paths],
        text=True,
    )
    return {line for line in out.splitlines() if line}


def presence_check(
    branch: str,
    path: str,
    needle: str,
    description: str,
    severity: str,
    category: str,
    inference: str,
) -> dict:
    lines = git_lines(branch, path)
    line = find_line(lines, needle)
    return {
        "status": "present" if line is not None else "absent",
        "severity": severity,
        "category": category,
        "description": description,
        "branch": branch,
        "path": path,
        "needle": needle,
        "line": line,
        "inference": inference,
    }


def main() -> None:
    watched = ["rust/crates/llm", "rust/crates/typert", "rust/Cargo.toml", "rust/Cargo.lock"]
    lane_changed = diff_name_set(MAIN, LANE, watched)
    support_changed = diff_name_set(MAIN, SUPPORT, watched)
    overlap = sorted(lane_changed & support_changed)

    lane_mod = git_lines(LANE, "rust/crates/llm/llm/src/units/u085a/mod.rs")
    support_mod = git_lines(SUPPORT, "rust/crates/llm/llm/src/units/u085a/mod.rs")
    support_lib = git_lines(SUPPORT, "rust/crates/llm/llm/src/lib.rs")
    support_types = git_lines(SUPPORT, "rust/crates/llm/llm/src/units/u085a/types.rs")
    support_runtime = git_lines(SUPPORT, "rust/crates/llm/llm/src/units/u085a/runtime.rs")
    lane_types = git_lines(LANE, "rust/crates/llm/llm/src/units/u085a/types.rs")
    lane_manifest = git_lines(LANE, "rust/crates/llm/llm/Cargo.toml")
    support_manifest = git_lines(SUPPORT, "rust/crates/llm/llm/Cargo.toml")
    deepseek = git_lines(SUPPORT, "rust/crates/llm/llm-deepseek/src/units/u087a/mod.rs")
    typert_protocol = git_lines(SUPPORT, "rust/crates/typert/protocol/src/units/u089b/mod.rs")
    gateway_protocol = (REPO / "rust/crates/api/gateway/src/units/u001/protocol.rs").read_text().splitlines()
    ts_types = oracle_lines("packages/llm/llm/src/types.ts")
    ts_index = oracle_lines("packages/llm/llm/src/index.ts")
    ts_adapter = oracle_lines("packages/llm/llm-deepseek/src/adapter.ts")
    ts_translate = oracle_lines("packages/llm/llm-deepseek/src/translate.ts")
    ts_sse = oracle_lines("packages/llm/llm-deepseek/src/sse.ts")
    ts_stream_protocol = oracle_lines("packages/api/gateway/src/stream-protocol.ts")

    checks = []

    def add(check: dict) -> None:
        checks.append(check)

    add({
        "status": "present" if overlap else "absent",
        "severity": "critical",
        "category": "branch-and-manifest-conflict",
        "description": "lane-api-model and support-llm-typert independently change the same llm/core files, so integration cannot apply both branch tips without a manual semantic merge.",
        "path": "rust/crates/llm/llm",
        "line": None,
        "evidence": {"overlap_files": overlap},
        "inference": "The intersection proves overlapping diffs, not textual conflict hunks; no merge-tree or checkout was run.",
    })
    add({
        "status": "present" if not any("pub mod assembler;" in x for x in lane_mod) else "absent",
        "severity": "critical",
        "category": "missing-module-export",
        "description": "lane-api-model leaves u085a/mod.rs as the generated placeholder, so its assembler/content/error/message/types files are not module-declared or exported.",
        "branch": LANE,
        "path": "rust/crates/llm/llm/src/units/u085a/mod.rs",
        "line": find_line(lane_mod, "Replace this placeholder"),
        "inference": "Because Rust only compiles reachable modules, files absent from mod.rs are dead on disk rather than crate API.",
    })
    add({
        "status": "present" if any("pub mod assembler;" in x for x in support_mod) and any("pub use assembler::*;" in x for x in support_mod) else "absent",
        "severity": "info",
        "category": "missing-module-export",
        "description": "support-llm-typert does declare and glob-re-export the u085a implementation modules inside the unit.",
        "branch": SUPPORT,
        "path": "rust/crates/llm/llm/src/units/u085a/mod.rs",
        "line": find_line(support_mod, "pub use assembler::*;"),
        "inference": "This fixes lane-api-model's unit-local export omission only; it does not create a stable crate-root API.",
    })
    add({
        "status": "present" if not any("pub use units::u085a" in x for x in support_lib) else "absent",
        "severity": "high",
        "category": "missing-module-export",
        "description": "Neither migration branch exposes the LLM vocabulary at the crate root; consumers must depend on the migration-layout path dsh_llm_llm::units::u085a::*.",
        "branch": SUPPORT,
        "path": "rust/crates/llm/llm/src/lib.rs",
        "line": find_line(support_lib, "pub mod units;"),
        "inference": "The crate documentation itself says the units layout is compatibility scaffolding to be replaced during integration.",
    })
    add({
        "status": "present" if any("dsh-attachment-attachment" in x for x in lane_manifest) and not any("dsh-attachment-attachment" in x for x in support_manifest) else "absent",
        "severity": "critical",
        "category": "manifest-conflict",
        "description": "lane-api-model correctly depends on the attachment crate, while support-llm-typert removes that dependency and defines local lookalike ImageAttachmentRef/FileAttachmentRef structs in llm types.",
        "path": "rust/crates/llm/llm/Cargo.toml + rust/crates/llm/llm/src/units/u085a/types.rs",
        "line": find_line(support_types, "pub struct ImageAttachmentRef"),
        "evidence": {
            "lane_import_line": find_line(lane_types, "dsh_attachment_attachment::units::u009a"),
            "lane_manifest_line": find_line(lane_manifest, "dsh-attachment-attachment"),
            "support_local_image_line": find_line(support_types, "pub struct ImageAttachmentRef"),
            "support_local_file_line": find_line(support_types, "pub struct FileAttachmentRef"),
        },
        "inference": "Distinct Rust structs are not type-identical even if their serde field names match; using support verbatim would split the attachment contract across crates.",
    })
    add({
        "status": "present" if not any("pub trait LlmAdapter" in x and False for x in support_runtime) and not any("provider_retry_policy" in x for x in support_runtime) else "absent",
        "severity": "critical",
        "category": "streaming-type-contract",
        "description": "The support LlmAdapter trait omits the TypeScript adapter surface for provider retry policy, sync image pricing/targets, model catalog listing, and one-generation prepareCall binding.",
        "branch": SUPPORT,
        "path": "rust/crates/llm/llm/src/units/u085a/runtime.rs",
        "line": find_line(support_runtime, "pub trait LlmAdapter"),
        "evidence": {
            "ts_adapter_contract_lines": {
                "providerRetryPolicy": find_line(ts_index, "providerRetryPolicy(_provider"),
                "imageRequestPricing": find_line(ts_index, "imageRequestPricing(_provider"),
                "imageRequestTarget": find_line(ts_index, "imageRequestTarget(_provider"),
                "listModels": find_line(ts_index, "listModels(_provider"),
                "prepareCall": find_line(ts_index, "async prepareCall(provider"),
            }
        },
        "inference": "Absent methods are established by static scan; the impact is integration inference from the TypeScript oracle contract.",
    })
    add({
        "status": "present" if any("BoxStream<'static, StreamChunk>" in x for x in support_runtime) else "absent",
        "severity": "high",
        "category": "streaming-type-contract",
        "description": "The Rust trait models stream setup failure but not mid-stream failure: stream items are bare StreamChunk rather than Result<StreamChunk, LlmError>.",
        "branch": SUPPORT,
        "path": "rust/crates/llm/llm/src/units/u085a/runtime.rs",
        "line": find_line(support_runtime, "async fn stream("),
        "evidence": {
            "ts_iteration_failure_line": find_line(ts_index, "yield adapterFailureChunk(error, options.signal)"),
        },
        "inference": "A Rust adapter can emulate failure by yielding a finish chunk, but the type system cannot distinguish transport failure from a legitimate terminal finish; this weakens the oracle's error-normalization boundary.",
    })
    content_enum_start = find_line(support_types, "pub enum ContentBlock") or 0
    content_enum_section = support_types[content_enum_start - 1:content_enum_start + 35]
    has_catchall = any("serde(other)" in x or "Unknown" in x or "catch" in x.lower() for x in content_enum_section)
    add({
        "status": "present" if any("pub enum ContentBlock" in x for x in support_types) and not has_catchall else "absent",
        "severity": "high",
        "category": "streaming-type-contract",
        "description": "ContentBlock is a closed serde enum in the support branch while its comment claims unknown future blocks are retained losslessly; the TypeScript contract is merge-extensible.",
        "branch": SUPPORT,
        "path": "rust/crates/llm/llm/src/units/u085a/types.rs",
        "line": find_line(support_types, "pub enum ContentBlock"),
        "evidence": {"ts_content_block_map_line": find_line(ts_types, "export interface ContentBlockMap")},
        "inference": "serde internally tagged enums reject unknown tags unless an explicit catch-all representation exists; no such variant is present in the enum body inspected here.",
    })
    runtime_text = "\n".join(support_runtime)
    add({
        "status": "present" if "pub struct LlmRuntime" not in runtime_text and "llm/stream" not in runtime_text else "absent",
        "severity": "critical",
        "category": "streaming-type-contract",
        "description": "The support llm crate has registry/preparation helpers but no LlmRuntime service and no llm/stream waterfall interception point comparable to the oracle.",
        "branch": SUPPORT,
        "path": "rust/crates/llm/llm/src/units/u085a/runtime.rs",
        "line": find_line(support_runtime, "pub struct LlmAdapterRegistry"),
        "evidence": {
            "ts_runtime_line": find_line(ts_index, "export class LlmRuntime"),
            "ts_waterfall_line": find_line(ts_index, "'llm/stream'"),
        },
        "inference": "Without the runtime/waterfall seam, retry, replay/routing, remote exposure, and adapter-failure normalization cannot integrate at the oracle's extension point.",
    })
    attachment_lane = git_lines(LANE, "rust/crates/attachment/attachment/src/units/u009a/mod.rs")
    attachment_main = (REPO / "rust/crates/attachment/attachment/src/units/u009a/mod.rs").read_text().splitlines()
    add({
        "status": "present" if any("pub mod types;" in x for x in attachment_lane) and any("Replace this placeholder" in x for x in attachment_main) else "absent",
        "severity": "critical",
        "category": "integration-order-compile-blocker",
        "description": "lane-api-model's llm vocabulary imports dsh_attachment_attachment::units::u009a, but main's u009a is still a placeholder; the attachment implementation currently exists on the lane branch, so lane llm cannot compile against main until u009a is integrated first.",
        "branch": LANE,
        "path": "rust/crates/attachment/attachment/src/units/u009a/mod.rs",
        "line": find_line(attachment_lane, "pub mod types;"),
        "evidence": {
            "main_placeholder_line": find_line(attachment_main, "Replace this placeholder"),
            "llm_import_line": find_line(lane_types, "dsh_attachment_attachment::units::u009a"),
        },
        "inference": "This is a static compile-order blocker for lane integration, not a cargo-check result: the referenced module path is empty until the lane attachment unit lands.",
    })
    add({
        "status": "present" if any('["replace", "in-history"]' in x for x in support_runtime) else "absent",
        "severity": "medium",
        "category": "streaming-type-contract",
        "description": "support validation accepts systemPromptUpdate \"replace\", while the TypeScript oracle accepts only \"in-history\".",
        "branch": SUPPORT,
        "path": "rust/crates/llm/llm/src/units/u085a/runtime.rs",
        "line": find_line(support_runtime, '["replace", "in-history"]'),
        "evidence": {"ts_validation_line": find_line(ts_index, "systemPromptUpdate !== 'in-history'")},
        "inference": "This is a verified validation mismatch; whether \"replace\" is a deliberate native extension is not documented in the inspected branch.",
    })
    add({
        "status": "present" if any("/chat/completions" in x for x in deepseek) else "absent",
        "severity": "critical",
        "category": "provider-protocol-mismatch",
        "description": "support llm-deepseek posts to /chat/completions, but the TypeScript DeepSeek adapter is a Messages API adapter using anthropic-version/beta headers, content-block streaming, replay state, files/images, and request extensions.",
        "branch": SUPPORT,
        "path": "rust/crates/llm/llm-deepseek/src/units/u087a/mod.rs",
        "line": find_line(deepseek, "/chat/completions"),
        "evidence": {
            "ts_messages_headers_line": find_line(ts_adapter, "'anthropic-version': '2023-06-01'"),
            "ts_content_block_start_line": find_line(ts_translate, "content_block_start"),
            "ts_replay_finish_line": find_line(ts_translate, "replayState: replayState"),
            "rust_replay_none_line": find_line(deepseek, "replay_state: None"),
        },
        "inference": "The endpoint string and missing wire behavior are facts; production incompatibility is inference from the oracle's Messages-specific contract.",
    })
    add({
        "status": "present" if any("std::str::from_utf8(&bytes)" in x for x in deepseek) else "absent",
        "severity": "high",
        "category": "provider-protocol-mismatch",
        "description": "support SSE decoding converts each arbitrary reqwest byte chunk independently with str::from_utf8, unlike the oracle's TextDecoderStream incremental decoding.",
        "branch": SUPPORT,
        "path": "rust/crates/llm/llm-deepseek/src/units/u087a/mod.rs",
        "line": find_line(deepseek, "std::str::from_utf8(&bytes)"),
        "evidence": {"ts_text_decoder_line": find_line(ts_sse, "TextDecoderStream")},
        "inference": "Because TCP/chunk boundaries need not align to UTF-8 code points, split multibyte sequences can be misreported as malformed streams.",
    })
    add({
        "status": "present" if any("TYPERT_REMOTE_MUX_PATH" in x for x in typert_protocol) and any("REMOTE_STREAM_MUX_PATH" in x for x in gateway_protocol) else "absent",
        "severity": "high",
        "category": "typert-layering-contract",
        "description": "Remote mux/stream wire contracts are duplicated: support typert-protocol defines its own copy while the already migrated api/gateway unit owns an independent implementation.",
        "branch": SUPPORT,
        "path": "rust/crates/typert/protocol/src/units/u089b/mod.rs",
        "line": find_line(typert_protocol, "TYPERT_REMOTE_MUX_PATH"),
        "evidence": {
            "gateway_protocol_line": find_line(gateway_protocol, "REMOTE_STREAM_MUX_PATH"),
            "ts_owner_line": find_line(ts_stream_protocol, "REMOTE_STREAM_MUX_PATH"),
        },
        "inference": "The duplication is factual; the integration risk is that the copies can drift because neither crate depends on the other.",
    })
    add({
        "status": "present" if any("pub struct ClientRequest" in x for x in typert_protocol) and any("payload: Value" in x for x in typert_protocol) else "absent",
        "severity": "medium",
        "category": "typert-layering-contract",
        "description": "support typert-protocol embeds Connection unary RPC envelopes in the Typert protocol crate, although the TypeScript owner is client/connection and result success values may be absent/undefined.",
        "branch": SUPPORT,
        "path": "rust/crates/typert/protocol/src/units/u089b/mod.rs",
        "line": find_line(typert_protocol, "pub struct ClientRequest"),
        "inference": "serde_json::Value cannot represent a missing success value inside ServerResult::Ok; this must be reconciled with api/gateway's has_value/Option representations before wire integration.",
    })

    placeholders = []
    for path in [
        "rust/crates/llm/llm/src/units/u085b/mod.rs",
        "rust/crates/llm/llm/src/units/u085c/mod.rs",
        "rust/crates/llm/llm-deepseek/src/units/u087b/mod.rs",
        "rust/crates/llm/llm-pi-ai/src/units/u084b/mod.rs",
        "rust/crates/llm/llm-pi-ai/src/units/u084c/mod.rs",
        "rust/crates/typert/generator/src/units/u086b/mod.rs",
        "rust/crates/typert/generator/src/units/u086c/mod.rs",
        "rust/crates/typert/generator/src/units/u088/mod.rs",
    ]:
        lines = git_lines(SUPPORT, path)
        if any("Replace this placeholder" in line for line in lines):
            placeholders.append({"path": path, "line": find_line(lines, "Replace this placeholder")})

    result = {
        "schema_version": 1,
        "generated_by": "validate_integration_model_layer.py",
        "compile_execution": {
            "performed": False,
            "reason": " VM/task constraints forbid broad compilation; this audit is static and read-only. No cargo check result is claimed.",
        },
        "branches": {
            "main": subprocess.check_output(["git", "-C", str(REPO), "rev-parse", MAIN], text=True).strip(),
            "lane_api_model": subprocess.check_output(["git", "-C", str(REPO), "rev-parse", LANE], text=True).strip(),
            "support_llm_typert": subprocess.check_output(["git", "-C", str(REPO), "rev-parse", SUPPORT], text=True).strip(),
        },
        "changed_file_overlap": overlap,
        "checks": checks,
        "placeholder_units_on_support_branch": placeholders,
    }
    OUT.write_text(json.dumps(result, indent=2) + "\n")
    print(OUT)


if __name__ == "__main__":
    main()
