#!/usr/bin/env python3
"""Build the machine-readable LLM provider/stream schema matrix.

The script is data-only: it writes schema-matrix.json and schema-matrix.csv in
this directory. It does not inspect or mutate the production checkouts.
"""

from __future__ import annotations

import csv
import json
from pathlib import Path

OUT = Path(__file__).resolve().parent

TS = "/Users/devin/repos/deepseek-harness"
PI = "/Users/devin/repos/deepseek-harness/packages/llm/llm-pi-ai/node_modules/@earendil-works/pi-ai"
RS = "/Users/devin/repos/deepseek-harness-gpui"


def ev(path: str, lines: str, fact: str) -> dict[str, str]:
    return {"path": path, "lines": lines, "fact": fact}


def row(
    row_id: str,
    category: str,
    feature: str,
    oracle: str,
    deepseek: str,
    openai: str,
    nvidia: str,
    rust: str,
    parity: str,
    implication: str,
    evidence: list[dict[str, str]],
    verification: str = "verified-source",
) -> dict[str, object]:
    return {
        "id": row_id,
        "category": category,
        "feature": feature,
        "oracle_behavior": oracle,
        "deepseek_messages_wire": deepseek,
        "pi_ai_openai_compatible_wire": openai,
        "nvidia_nim_behavior": nvidia,
        "rust_target_observed": rust,
        "rust_parity": parity,
        "migration_implication": implication,
        "verification": verification,
        "evidence": evidence,
    }


canonical_schema = {
    "content_blocks": [
        {
            "type": "text",
            "shape": {"type": "literal 'text'", "text": "string"},
            "notes": "Plain end-user-visible text.",
            "evidence": [ev(f"{TS}/packages/llm/llm/src/types.ts", "68-72", "TextBlock is type/text plus text string")],
        },
        {
            "type": "reasoning",
            "shape": {"type": "literal 'reasoning'", "text": "string"},
            "notes": "Reasoning/thinking is distinct from visible text.",
            "evidence": [ev(f"{TS}/packages/llm/llm/src/types.ts", "74-78", "ReasoningBlock stores reasoning in text")],
        },
        {
            "type": "image",
            "shape": {"type": "literal 'image'", "attachment": "ImageAttachmentRef", "offloaded": "optional true"},
            "notes": "Durable raster reference; user messages may carry images in current production adapters. An offloaded image projects to text.",
            "evidence": [ev(f"{TS}/packages/llm/llm/src/types.ts", "80-96", "ImageBlock attachment and offloaded marker")],
        },
        {
            "type": "file",
            "shape": {"type": "literal 'file'", "attachment": "FileAttachmentRef"},
            "notes": "Files never reach providers natively; runtime projects each occurrence to deterministic handle text.",
            "evidence": [
                ev(f"{TS}/packages/llm/llm/src/types.ts", "98-109", "FileBlock is durable user content and providers see projected text"),
                ev(f"{TS}/packages/llm/llm/src/index.ts", "1082-1086", "runtime projectFilesToText before dispatch"),
            ],
        },
        {
            "type": "tool-call",
            "shape": {"type": "literal 'tool-call'", "id": "ToolCallId", "name": "string", "arguments": "raw JSON string"},
            "notes": "Model-requested invocation; arguments remain the raw JSON string in the canonical stream/message model.",
            "evidence": [ev(f"{TS}/packages/llm/llm/src/types.ts", "111-119", "ToolCallBlock fields")],
        },
        {
            "type": "tool-addition",
            "shape": {"type": "literal 'tool-addition'", "toolName": "string", "tool": "never"},
            "notes": "Activates one historically declared tool; inline definitions are reserved against.",
            "evidence": [ev(f"{TS}/packages/llm/llm/src/types.ts", "121-131", "ToolAdditionBlock fields")],
        },
        {
            "type": "tool-removal",
            "shape": {"type": "literal 'tool-removal'", "toolName": "string"},
            "notes": "Records dynamic removal of a session-local tool.",
            "evidence": [ev(f"{TS}/packages/llm/llm/src/types.ts", "133-137", "ToolRemovalBlock fields")],
        },
    ],
    "message_roles": {
        "system": {"content": "ContentBlock[]", "source": "system-prompt source only"},
        "developer": {"content": "incremental session changes, especially tool additions/removals"},
        "user": {"content": "user input blocks including file/image references"},
        "assistant": {"content": "model output blocks", "source": "kind=model plus provider/model/replayState"},
        "tool": {"content": "tool result blocks", "toolCallId": "answers provider call id", "isError": "optional boolean"},
        "evidence": [
            ev(f"{TS}/packages/llm/llm/src/message.ts", "163-221", "shared message base plus five closed role specializations"),
            ev(f"{TS}/packages/llm/llm/src/message.ts", "8-31", "assistant model source and tool source metadata"),
        ],
    },
    "generate_options": {
        "required": ["provider", "model", "messages"],
        "optional": [
            "reasoningEffort", "system", "tools", "toolHistory", "temperature", "maxTokens", "stop", "signal", "sessionId", "purpose",
        ],
        "notes": "Loop-built requests carry derived ordered history; hand-built one-shots may include identity-free user input and system text.",
        "evidence": [ev(f"{TS}/packages/llm/llm/src/types.ts", "560-606", "GenerateOptions schema")],
    },
    "tool_schema": {
        "required": ["name", "description", "parameters"],
        "optional": ["deferLoading"],
        "parameters_shape": "Record<string, unknown> JSON Schema object",
        "evidence": [ev(f"{TS}/packages/llm/llm/src/types.ts", "510-528", "ToolSchema shape")],
    },
    "stream_chunks": [
        {"type": "block-start", "fields": ["index", "blockType"]},
        {"type": "text-delta", "fields": ["index", "text"]},
        {"type": "reasoning-delta", "fields": ["index", "text"]},
        {"type": "tool-call-delta", "fields": ["index", "id", "optional name", "argumentsDelta"]},
        {"type": "block-end", "fields": ["index", "block"]},
        {"type": "usage", "fields": ["usage"]},
        {"type": "finish", "fields": ["reason", "optional replayState"]},
    ],
    "stream_contract": "Block indexes correlate interleaved deltas; block-end carries the assembled block; usage precedes terminal finish and nothing follows it.",
    "stream_evidence": [ev(f"{TS}/packages/llm/llm/src/types.ts", "488-508", "canonical StreamChunk union and ordering contract")],
    "finish_reasons": [
        {"kind": "stop", "extra": []},
        {"kind": "tool-calls", "extra": []},
        {"kind": "max-tokens", "extra": []},
        {"kind": "aborted", "extra": ["failure"]},
        {"kind": "error", "extra": ["failure"]},
    ],
    "finish_evidence": [ev(f"{TS}/packages/llm/llm/src/types.ts", "159-172", "canonical FinishReason union")],
    "token_usage": {
        "required": ["inputTokens", "outputTokens"],
        "optional": ["totalTokens", "cacheReadTokens", "cacheWriteTokens", "reasoningTokens"],
        "counting_rule": "inputTokens is uncached input only; cached input is separate, so billed input is input+cacheRead+cacheWrite. Adapters whose provider folds cache hits into prompt tokens subtract them.",
        "evidence": [ev(f"{TS}/packages/llm/llm/src/types.ts", "174-196", "TokenUsage disjoint-count rule")],
    },
    "failure": {
        "required": ["message", "code"],
        "optional": ["status", "providerRetryAfterMs", "requestId", "offloadImages"],
        "evidence": [ev(f"{TS}/packages/llm/llm/src/types.ts", "47-66", "LlmFailure serializable shape")],
    },
    "failure_codes": {
        "retry_choice_codes": ["EMPTY_RESPONSE", "MALFORMED_RESPONSE", "QUOTA", "RATE_LIMIT", "SERVER", "STREAM_CLOSED", "TIMEOUT", "TRANSPORT"],
        "notable_nonretry_codes": ["ABORTED", "AUTH", "CONTENT_REFUSED", "CONTEXT_WINDOW_EXCEEDED", "IMAGE_OFFLOAD_REQUIRED", "INVALID_REQUEST", "UNSUPPORTED_CONTENT", "UNSUPPORTED_REASONING_EFFORT"],
        "evidence": [ev(f"{TS}/packages/llm/llm/src/error.ts", "17-74", "built-in failure-code registry and retry choices")],
    },
    "replay_envelope": {
        "shape": {"response": "adapter-private lossless JSON", "blocks": "optional index-aligned adapter-private metadata array"},
        "evidence": [ev(f"{TS}/packages/llm/llm/src/types.ts", "467-486", "ReplayEnvelope split")],
    },
    "assembly_rules": [
        "On max-tokens, all tool-call blocks are dropped because truncated calls cannot execute safely.",
        "Interrupted streams retain only closed/open non-whitespace text and reasoning blocks; tool calls are omitted.",
        "Replay block metadata is pruned in step with dropped blocks or discarded when lengths do not align.",
    ],
    "assembly_evidence": [ev(f"{TS}/packages/llm/llm/src/assembler.ts", "130-179", "BlockAssembler drop/interruption/replay pruning rules")],
}

provider_schemas = {
    "deepseek_messages_direct": {
        "wire_family": "DeepSeek-supported subset of Anthropic Messages; not OpenAI Chat Completions",
        "endpoint": "POST {messagesApiRoot(baseURL)}/messages; public default baseURL is https://api.deepseek.com/anthropic",
        "request": {
            "required": {"model": "string", "stream": "true", "max_tokens": "number", "messages": "WireMessage[]", "thinking": "{type:'enabled'|'disabled'}"},
            "optional": {"system": "string", "output_config": "{effort:'low'|'high'|'max'}", "temperature": "number", "stop_sequences": "string[]", "tools": "{name,description,input_schema,defer_loading?}[]"},
            "message_roles": ["user", "assistant", "system"],
            "content_blocks": [
                "text {type,text}",
                "image source base64 {media_type,data}",
                "image source file {file_id}",
                "tool_addition/tool_removal {tool:{type:'tool_reference',name}}",
                "thinking {thinking,signature?}",
                "tool_use {id,name,input object}",
                "tool_result {tool_use_id,content WireInput[],is_error?}",
            ],
        },
        "response_sse": {
            "events_used": ["message_start", "content_block_start", "content_block_delta", "content_block_stop", "message_delta", "message_stop", "error"],
            "delta_types": ["text_delta", "thinking_delta", "signature_delta", "input_json_delta"],
            "stop_reasons": {"end_turn": "stop", "stop_sequence": "stop", "tool_use": "tool-calls", "max_tokens": "max-tokens", "refusal": "CONTENT_REFUSED error"},
            "usage_fields": ["input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"],
        },
        "headers": ["content-type: application/json", "accept: text/event-stream", "anthropic-version: 2023-06-01", "anthropic-beta when files/tool changes used", "x-api-key through DeepSeek auth", "x-deepseek-harness-user-id", "optional x-deepseek-harness-session-id", "optional x-deepseek-harness-compact"],
        "files_api": {
            "upload": "POST /files multipart/form-data with expires_after[anchor]=created_at, expires_after[seconds], file",
            "list": "GET /files?after_id&limit -> data,first_id,last_id,has_more",
            "retrieve": "GET /files/{id} -> file object",
            "delete": "DELETE /files/{id} -> {id,type:'file_deleted'}",
            "object_wire_fields": ["id", "type='file'", "mime_type", "size_bytes", "created_at", "filename"],
            "limits": {"upload_bytes": 134217728, "min_expiry_seconds": 3600, "max_expiry_seconds": 2592000, "stored_file_count": 10000, "stored_file_bytes": 26843545600},
        },
        "evidence": [
            ev(f"{TS}/packages/llm/llm-deepseek/src/wire-types.ts", "1-41", "direct Messages wire request/content schema"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/config.ts", "124-128", "public Anthropic-protocol base URL and trusted endpoint env"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/adapter.ts", "150-177", "HTTP method, headers, and SSE dispatch"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/files-api.ts", "11-20", "Files API size/expiry/quota constants"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/files-api.ts", "221-307", "Files upload/list/retrieve/delete wire operations"),
        ],
    },
    "pi_ai_openai_completions": {
        "wire_family": "OpenAI Chat Completions compatible SSE",
        "request_built_by_pi_ai": {
            "fixed": {"model": "model id", "messages": "converted messages", "stream": True},
            "conditional": ["stream_options.include_usage", "store=false", "max_tokens or max_completion_tokens", "temperature", "tools", "tool_choice", "prompt_cache_key/prompt_cache_retention", "reasoning/thinking extensions", "samplingParams"],
        },
        "message_projection": {
            "system": "leading or replayed system updates become system or developer role text depending on compat",
            "user": "string or content parts text/image_url(data URL)",
            "assistant": "plain string content when possible, optional reasoning fields/reasoning_details, optional tool_calls function/custom entries",
            "tool_result": "role tool with string content and tool_call_id, optional name; images in tool results become a following user message with image_url parts when model accepts images",
        },
        "stream_input_chunks": {
            "choice_delta_fields": ["content", "reasoning_content", "reasoning", "reasoning_text", "reasoning_details", "tool_calls"],
            "finish_reasons": ["stop/end", "length", "tool_calls/function_call", "content_filter", "network_error", "unknown"],
            "usage_fields": ["prompt_tokens", "completion_tokens", "prompt_tokens_details.cached_tokens", "prompt_cache_hit_tokens", "cached_tokens", "prompt_tokens_details.cache_write_tokens", "completion_tokens_details.reasoning_tokens"],
        },
        "tool_wire_shape": "function tools are {type:'function',function:{name,description,parameters,strict?}}; grammar-capable tools can be type custom with custom.format. Historical assistant function calls carry id/type/function{name,arguments JSON string}.",
        "evidence": [
            ev(f"{PI}/dist/api/openai-completions.js", "572-615", "OpenAI-compatible request envelope construction"),
            ev(f"{PI}/dist/api/openai-completions.js", "875-1140", "message/image/tool-result conversion"),
            ev(f"{PI}/dist/api/openai-completions.js", "1141-1172", "tool schema conversion"),
            ev(f"{PI}/dist/api/openai-completions.js", "1173-1224", "usage and finish-reason mapping"),
        ],
    },
    "nvidia_nim_openai_compatible": {
        "provider_fact": "pi-ai catalog provider id nvidia uses openai-completions at https://integrate.api.nvidia.com/v1 with NVIDIA_API_KEY ambient auth.",
        "deepseek_v41_flash_catalog_fact": {
            "id": "deepseek-ai/deepseek-v4.1-flash",
            "api": "openai-completions",
            "provider": "nvidia",
            "headers": {"NVCF-POLL-SECONDS": "3600"},
            "reasoning": True,
            "input": ["text", "image"],
            "compat": {
                "supportsStore": False,
                "supportsDeveloperRole": False,
                "supportsReasoningEffort": False,
                "maxTokensField": "max_tokens",
                "supportsLongCacheRetention": False,
                "supportsStrictMode": False,
                "requiresReasoningContentOnAssistantMessages": True,
                "thinkingFormat": "deepseek",
            },
            "contextWindow": 1000000,
            "maxTokens": 384000,
            "thinkingLevelMap": {"minimal": None, "low": None, "medium": None, "high": "high", "max": "max"},
            "inputLimits.images.resize": {"maxWidth": 2000, "maxHeight": 2000, "maxBytes": 4718592, "jpegQuality": 80},
        },
        "rust_note": "The Rust client documentation names NVIDIA_NIM_API_KEY and says the NIM route is a configuration seam, not a verified NIM route.",
        "evidence": [
            ev(f"{PI}/dist/providers/nvidia.js", "5-13", "NVIDIA provider endpoint/auth/api"),
            ev(f"{PI}/dist/providers/data/nvidia.json", "1", "generated NVIDIA catalog including DeepSeek V4.1 Flash compat facts"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/provider-data.generated.ts", "32", "provider data endpoint and NVIDIA_API_KEY env"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions.rs", "1-8", "Rust NIM seam explicitly unverified"),
        ],
    },
    "rust_current_chat_completions": {
        "input_shape": "caller-supplied serde_json::Map body; client forcibly inserts model, stream=true, n=1. No typed messages/tools/files/images schema exists in this client.",
        "event_shape": [
            "ReasoningDelta(String)",
            "TextDelta(String)",
            "ToolCallDelta{index,id?,name?,arguments?}",
            "ToolCall{index,id,name,arguments}",
            "Usage{input_tokens,output_tokens,total_tokens?}",
            "Finish(Stop|Length|ToolCalls|ContentFilter|Other)",
        ],
        "error_shape": "Result<ChatEvent,ProviderError>; ProviderError has kind,status?,retry_after? and intentionally does not expose provider message text.",
        "evidence": [
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions.rs", "115-159", "Rust request insertion and HTTP open"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/stream.rs", "10-50", "Rust event/tool/finish/usage shapes"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/error.rs", "6-40", "Rust error kind and ProviderError shape"),
        ],
    },
}

rows = [
    row(
        "canonical-content-blocks", "canonical", "content block vocabulary",
        "Seven core block types: text, reasoning, image, file, tool-call, tool-addition, tool-removal; merge-extensible by type.",
        "Direct DeepSeek can represent text, reasoning as signed thinking, tool calls as tool_use, images as base64/file inputs, tool addition/removal references; file blocks are already text-projected.",
        "pi-ai represents text/thinking/toolCall and user/tool images; harness tool addition/removal becomes system messages with toolsAdded/toolsRemoved only when the route supports mid-conversation updates, otherwise runtime filters/rebases.",
        "NIM inherits the OpenAI-compatible projection; no direct support for canonical file blocks or addition/removal blocks on the wire.",
        "No canonical content-block Rust enum was found in the implemented client; it accepts untyped JSON request bodies.",
        "missing",
        "Implement canonical content/message types before provider serializers; otherwise file/image/tool-update behavior cannot be typechecked or projected.",
        [
            ev(f"{TS}/packages/llm/llm/src/types.ts", "139-157", "ContentBlockMap contains seven core entries"),
            ev(f"{TS}/packages/llm/llm/src/content.ts", "352-437", "route-aware tool-update projection"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions.rs", "115-127", "Rust body is a serde_json Map with only model/stream/n inserted"),
        ],
    ),
    row(
        "canonical-message-roles", "canonical", "message roles and correlation",
        "Closed roles system, developer, user, assistant, tool; tool results carry toolCallId and optional isError; assistant source carries provider/model/replayState.",
        "DeepSeek serializes tool results as user-role tool_result blocks and validates immediate matching against prior assistant tool_use ids.",
        "OpenAI projection uses system/developer, user, assistant, tool roles; tool results use tool_call_id.",
        "NIM uses the same OpenAI-compatible roles. Assistant content is deliberately a plain string because array content caused DeepSeek V3.2 via NVIDIA NIM to mirror structure recursively.",
        "No role serializer; caller can pass arbitrary messages JSON.",
        "missing",
        "A Rust serializer must own role conversion and tool-call/result adjacency validation rather than trusting caller JSON.",
        [
            ev(f"{TS}/packages/llm/llm/src/message.ts", "175-221", "canonical role map"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/serialize.ts", "118-146", "DeepSeek tool result ordering and matching validation"),
            ev(f"{PI}/dist/api/openai-completions.js", "998-1005", "plain-string assistant content avoids NVIDIA NIM recursive content-block mirroring"),
        ],
    ),
    row(
        "canonical-generate-options", "canonical", "model request envelope",
        "GenerateOptions requires provider/model/messages and optionally carries reasoningEffort, system, tools, toolHistory, temperature, maxTokens, stop, signal, sessionId, purpose.",
        "Direct DeepSeek maps model, maxTokens, temperature, stop, tools, reasoning effort, system and messages into the Messages request; session/purpose become headers/extension inputs, not prompt content.",
        "pi-ai maps temperature/maxTokens/sessionId/reasoning and rejects GenerateOptions.stop as UNSUPPORTED_OPTION.",
        "NIM OpenAI-compatible catalog uses max_tokens and, for DeepSeek V4.1 Flash, thinkingFormat deepseek but supportsReasoningEffort=false.",
        "Rust config owns provider/model/key env; caller body can include arbitrary options; there is no typed stop/session/purpose/reasoning/toolHistory equivalent.",
        "partial",
        "Raw-map flexibility is useful for a transport spike but is not parity with the canonical request seam.",
        [
            ev(f"{TS}/packages/llm/llm/src/types.ts", "564-606", "GenerateOptions fields"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/adapter.ts", "412-414", "pi-ai adapter rejects stop"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/serialize.ts", "147-168", "DeepSeek request defaults and option mapping"),
            ev(f"{PI}/dist/providers/data/nvidia.json", "1", "NVIDIA DeepSeek V4.1 Flash max_tokens/deepseek-thinking compat facts"),
        ],
    ),
    row(
        "canonical-stream-events", "canonical", "stream chunk protocol",
        "Canonical chunks are indexed block-start, text/reasoning/tool-call deltas, block-end, usage, finish; usage comes before terminal finish.",
        "DeepSeek translator emits indexed block-start/end around text/reasoning/tool-call content, final usage, then finish with replay state.",
        "pi-ai adapter translates native start/end events into the same canonical chunk union, including usage before finish.",
        "NIM events enter through the same OpenAI-completions pi-ai normalization path in the TypeScript oracle.",
        "Rust emits unindexed ReasoningDelta/TextDelta, indexed ToolCallDelta, then completed ToolCall values after the stream ends, optional Usage, Finish. There are no block-start/block-end events and no replayState.",
        "partial",
        "The Rust decoder covers a useful delta subset but cannot reconstruct canonical interleaved block boundaries or replay metadata.",
        [
            ev(f"{TS}/packages/llm/llm/src/types.ts", "488-508", "canonical stream protocol and ordering"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/translate.ts", "111-180", "DeepSeek translation order and terminal usage/finish"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/stream.ts", "153-254", "pi-ai native event translation"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/stream.rs", "10-23", "Rust ChatEvent variants"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/tests.rs", "46-64", "Rust completed tools precede usage and finish"),
        ],
    ),
    row(
        "canonical-finish-error", "canonical", "finish and error terminal semantics",
        "Finish reasons are stop, tool-calls, max-tokens, aborted(failure), error(failure). Adapter throws are normalized by LlmRuntime into terminal error/aborted finish chunks.",
        "DeepSeek refusal produces final usage then CONTENT_REFUSED; missing stop/settled blocks are malformed; empty successful responses are EMPTY_RESPONSE.",
        "pi-ai maps stop/length/toolUse to canonical success reasons, aborted to aborted, pending/deferred/error to error failures with classified codes.",
        "NIM network_error/content_filter become provider error outcomes in pi-ai; unknown finish reasons also become errors.",
        "Rust FinishReason has Stop, Length, ToolCalls, ContentFilter, Other; provider/stream failures are Err(ProviderError), not terminal canonical finish chunks. Empty successful stop is EmptyResponse error.",
        "partial",
        "Rust needs an adapter-boundary normalization layer that converts transport failure into canonical terminal failure chunks while preserving consumer-thrown errors separately.",
        [
            ev(f"{TS}/packages/llm/llm/src/types.ts", "159-172", "canonical finish reasons"),
            ev(f"{TS}/packages/llm/llm/src/index.ts", "1169-1178", "adapter failure becomes error/aborted finish"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/translate.ts", "91-104", "DeepSeek refusal and stop mapping"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/stream.ts", "88-136", "pi-ai stop/error classification"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/stream.rs", "34-41", "Rust FinishReason enum"),
        ],
    ),
    row(
        "token-usage", "accounting", "token usage shape and cache accounting",
        "Canonical usage has disjoint uncached input plus cacheRead/cacheWrite, output, optional total and reasoning tokens.",
        "Direct DeepSeek reads input_tokens/output_tokens/cache_read_input_tokens/cache_creation_input_tokens and derives total as their sum.",
        "pi-ai parses OpenAI prompt/completion tokens, subtracts cached/read/write tokens from prompt_tokens, and computes total; the harness adapter currently copies input/output/total/cacheRead/cacheWrite but not pi-ai reasoning into reasoningTokens.",
        "NIM is OpenAI-compatible; actual emission of usage and cache detail depends on endpoint/model. Catalog facts do not prove live usage behavior.",
        "Rust parses only prompt_tokens, completion_tokens,total_tokens and renames them input/output/total; it does not parse cache details or reasoning tokens and does not subtract cache hits.",
        "partial",
        "Extend Rust Usage with nested/cache fields and implement the oracle's disjoint-count rule before using usage for cost or context decisions.",
        [
            ev(f"{TS}/packages/llm/llm/src/types.ts", "174-196", "canonical disjoint token accounting"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/translate.ts", "35-44", "DeepSeek usage wire field mapping"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/translate.ts", "157-175", "DeepSeek total derivation and usage emission"),
            ev(f"{PI}/dist/api/openai-completions.js", "1173-1202", "OpenAI-compatible cache subtraction and reasoning parse"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/stream.ts", "18-32", "pi-ai harness mapUsage omits reasoningTokens"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/stream.rs", "43-50", "Rust Usage fields"),
        ],
    ),
    row(
        "files-never-native", "multimodal", "file attachments",
        "Canonical file blocks never reach providers; every route receives deterministic handle text naming the file, byte size, digest, and read-only saved path.",
        "Direct DeepSeek receives that text only; separate DeepSeek Files API usage is for images, not canonical file blocks.",
        "pi-ai receives that text only.",
        "NIM receives that text only in the TypeScript design.",
        "No file projection exists in Rust chat_completions because no canonical file block or attachment reference type exists there.",
        "missing",
        "Implement attachment refs and unconditional projectFilesToText before any provider dispatch.",
        [
            ev(f"{TS}/packages/llm/llm/src/types.ts", "98-109", "file block contract"),
            ev(f"{TS}/packages/llm/llm/src/content.ts", "146-161", "deterministic file handle text"),
            ev(f"{TS}/packages/llm/llm/src/index.ts", "1082-1086", "runtime projects files before dispatch"),
        ],
    ),
    row(
        "images-deepseek", "multimodal", "DeepSeek image input and pricing",
        "Image blocks are durable references. Text-only routes get stable omission text; image-capable routes get preview handle text plus encoded image data or file reference. Offloaded images become placeholders.",
        "Direct DeepSeek supports images only in user/tool-result content, uses deterministic request versions, tries Files API file references first and falls back to inline base64, and enforces raw/base64/count budgets with IMAGE_OFFLOAD_REQUIRED.",
        "pi-ai inlines image data as base64 ImageContent after attachment preparation and enforces base64/count budgets.",
        "NIM DeepSeek V4.1 Flash catalog declares text+image and per-image resize max 2000x2000, maxBytes 4,718,592, jpegQuality 80.",
        "Rust has no attachment/image type or serializer; a caller could hand-build image_url JSON but nothing validates modality, bounds, offload, or deterministic pricing.",
        "missing",
        "Port attachment reference, image target/resize, offload and pricing semantics as a seam before enabling image input in Rust.",
        [
            ev(f"{TS}/packages/llm/llm-deepseek/src/images.ts", "44-64", "DeepSeek image preparation and capability checks"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/serialize.ts", "66-80", "DeepSeek handle text plus base64/file image serialization"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/request-pricing.ts", "20-32", "DeepSeek request image count/byte/dimension constants"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/context.ts", "336-380", "pi-ai image conversion and budget checks"),
            ev(f"{PI}/dist/providers/data/nvidia.json", "1", "NVIDIA DeepSeek V4.1 Flash image input/resize facts"),
        ],
    ),
    row(
        "deepseek-files-api", "multimodal", "DeepSeek Files API image references",
        "DeepSeek image transport uses the Files API to reuse deterministic request images, with upload expiry and quota recovery; failure can fall back to inline base64.",
        "Files API operations are upload/list/retrieve/delete. Upload is multipart with expires_after anchor/seconds and file. Wire file objects carry id,type,mime_type,size_bytes,created_at,filename; the validated internal projection retains id,bytes,createdAt,filename plus upload-time expiry. Constants: 128 MiB upload cap, expiry 3600..2592000 seconds, 10k files, 25 GiB storage.",
        "Not applicable to pi-ai OpenAI-compatible routes; they inline data URLs.",
        "Not applicable to NIM OpenAI-compatible routes in the TypeScript oracle.",
        "No Rust Files API client or file-id image source support exists in chat_completions.",
        "missing",
        "Treat Files API as a separate provider capability, not as part of the generic OpenAI-compatible client.",
        [
            ev(f"{TS}/packages/llm/llm-deepseek/src/files-api.ts", "11-20", "Files API limits"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/files-api.ts", "134-170", "multipart upload encoding"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/files-api.ts", "221-307", "upload/list/retrieve/delete contracts"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/adapter.ts", "108-127", "file-id preparation with inline fallback"),
        ],
    ),
    row(
        "tool-schema-and-calls", "tools", "tool schema, streaming calls, and results",
        "Canonical ToolSchema is name/description/parameters plus optional deferLoading. ToolCallBlock arguments are raw JSON strings. Assembler drops all tool calls on max-tokens and omits them after interruption.",
        "DeepSeek tools wire as name/description/input_schema/defer_loading; response tool_use input is an object on history replay but streams input_json_delta raw JSON. Results must immediately match prior calls.",
        "OpenAI-compatible tools wire as function or custom tools. pi-ai parses completed tool arguments to objects, then the harness serializes them back to raw JSON; malformed completed arguments cause MALFORMED_RESPONSE except truncated max-token output.",
        "NIM catalog DeepSeek sets supportsStrictMode=false; strict JSON-schema flags must not be assumed.",
        "Rust accumulates function.arguments strings per tool index, emits completed ToolCall only for Stop or ToolCalls finishes, requires nonempty id/name and a JSON object, skips completion on Length. No tool schema serializer or deferred tool-update support exists.",
        "partial",
        "Rust low-level tool delta handling is a useful subset, but canonical raw-string streaming, indexed content blocks, tool update projection, and execution-safety semantics remain missing.",
        [
            ev(f"{TS}/packages/llm/llm/src/types.ts", "510-528", "canonical ToolSchema"),
            ev(f"{TS}/packages/llm/llm/src/assembler.ts", "130-179", "assembler max-token/interrupted tool behavior"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/serialize.ts", "160-167", "DeepSeek tool wire schema"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/stream.ts", "207-224", "pi-ai parsed arguments are serialized back to raw JSON"),
            ev(f"{PI}/dist/providers/data/nvidia.json", "1", "NVIDIA DeepSeek supportsStrictMode=false"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/stream.rs", "194-207", "Rust completed tool validation/emission"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/tests.rs", "85-115", "Rust length finish preserves partial tool without completion"),
        ],
    ),
    row(
        "tool-updates", "tools", "mid-conversation tool additions/removals",
        "Runtime projects developer messages according to exact-route toolUpdate capability: absent sends current complete declarations and strips updates; in-history supports addition/removal; addition-only rebuilds on removals or additions to an empty set.",
        "Direct DeepSeek built-in deepseek-flash declares toolUpdate addition-only; serializer emits tool_addition/tool_removal references in system-role updates and uses anthropic-beta tool changes header when present.",
        "pi-ai maps developer messages to system messages with toolsAdded/toolsRemoved, but actual use depends on pi-ai protocol capabilities; Anthropic all-deferred updates need a placeholder initial tool.",
        "OpenAI-compatible/NIM auto-detection sets supportsMidConvoSystemMessages=false and supportsMidConvoToolAdditions=false, so update blocks are not native mid-conversation wire state.",
        "No Rust support.",
        "missing",
        "Port projectToolUpdates exactly before supporting dynamic tools in Rust; do not leak unsupported developer blocks into provider JSON.",
        [
            ev(f"{TS}/packages/llm/llm/src/content.ts", "352-437", "canonical tool update projection algorithm"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/models.ts", "8-23", "built-in DeepSeek catalog capabilities"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/serialize.ts", "91-102", "DeepSeek developer block serialization"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/adapter.ts", "144-149", "DeepSeek anthropic-beta files/tool-changes headers"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/context.ts", "139-169", "pi-ai developer system update conversion"),
            ev(f"{PI}/dist/api/openai-completions.js", "1301-1305", "OpenAI-compatible detected mid-conversation capability defaults false"),
        ],
    ),
    row(
        "system-updates", "conversation", "system prompt updates in history",
        "Leading system messages form the system prompt. Later updates use exact-route systemPromptUpdate capability; unsupported routes use provider-specific reminder/projections.",
        "Direct DeepSeek joins leading system text into the top-level system field; models declaring in-history receive later system updates after a preceding user/tool-result turn.",
        "pi-ai puts leading system text in systemPrompt; unsupported mid-conversation system messages become user-role <system-reminder> wrappers.",
        "NIM OpenAI-compatible auto-detection does not support native mid-conversation system messages, so reminder projection applies in the TypeScript pi-ai design.",
        "No Rust system-message projection exists; caller JSON decides roles.",
        "missing",
        "Port splitSystemPrompt and route-capability-aware projection before adding multi-turn system updates.",
        [
            ev(f"{TS}/packages/llm/llm-deepseek/src/serialize.ts", "81-117", "DeepSeek system update placement"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/context.ts", "108-137", "pi-ai system prompt split/context envelope"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/context.ts", "199-207", "unsupported mid-conversation system becomes system-reminder user text"),
        ],
    ),
    row(
        "reasoning", "reasoning", "reasoning effort and reasoning content",
        "Canonical reasoning content is separate from visible text; exact model metadata lists supported effort ids and adapter defaults.",
        "Direct DeepSeek supports off/low/high/max; thinking disabled forces off. Wire uses thinking.type enabled/disabled and output_config.effort for low/high/max. Signatures are replay metadata.",
        "pi-ai thinking levels map through model thinkingLevelMap and provider compat. OpenAI stream reasoning can arrive in reasoning_content, reasoning, reasoning_text, or reasoning_details.",
        "NIM DeepSeek V4.1 Flash supports only high/max non-null levels, thinkingFormat=deepseek, supportsReasoningEffort=false, requiresReasoningContentOnAssistantMessages=true.",
        "Rust decoder accepts reasoning_content/reasoning/reasoning_text deltas but has no effort selection, thinking replay signatures, reasoningDetails preservation, or assistant-history reasoning_content serializer.",
        "partial",
        "Delta decoding alone is insufficient; request construction and replay/history behavior drive NIM correctness.",
        [
            ev(f"{TS}/packages/llm/llm-deepseek/src/model-info.ts", "7-32", "DeepSeek off/low/high/max effort choices"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/serialize.ts", "147-157", "DeepSeek thinking/output_config request mapping"),
            ev(f"{PI}/dist/api/openai-completions.js", "390-428", "OpenAI-compatible reasoning delta fields/details"),
            ev(f"{PI}/dist/providers/data/nvidia.json", "1", "NVIDIA DeepSeek thinking compatibility facts"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/stream.rs", "67-74", "Rust reasoning delta fields"),
        ],
    ),
    row(
        "replay-state", "persistence", "provider-native replay metadata",
        "Successful finish may carry ReplayEnvelope response plus index-aligned block metadata; assembler prunes it with dropped blocks.",
        "Direct DeepSeek replay is {kind:'deepseek-messages',version:1,model} plus per-block text/reasoning/tool-call entries where reasoning may carry signature.",
        "pi-ai replay is {kind:'pi-ai',version:2,api,provider,model,stopReason,...} plus per-block textSignature/thinkingSignature/redacted/thoughtSignature/namespace metadata.",
        "NIM reasoning details/signatures therefore matter when replaying assistant history through pi-ai/OpenAI-compatible endpoints.",
        "Rust has no replayState in ChatEvent or assistant persistence model.",
        "missing",
        "Do not attempt multi-turn reasoning continuity in Rust until replay envelope validation and projection exist.",
        [
            ev(f"{TS}/packages/llm/llm/src/types.ts", "467-486", "canonical ReplayEnvelope"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/replay.ts", "24-31", "DeepSeek replay envelope construction"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/replay.ts", "16-44", "pi-ai replay schema"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/replay.ts", "72-116", "pi-ai replay construction"),
        ],
    ),
    row(
        "error-shape", "errors", "failure taxonomy and facts",
        "Canonical LlmFailure requires message/code and may include HTTP status, provider retry delay, request id, and image offload count. Built-in codes include AUTH, RATE_LIMIT, QUOTA, CONTEXT_WINDOW_EXCEEDED, EMPTY_RESPONSE, MALFORMED_RESPONSE, TRANSPORT, TIMEOUT, SERVER, CONTENT_REFUSED, IMAGE_OFFLOAD_REQUIRED and others.",
        "DeepSeek HTTP/in-band errors classify auth/quota/rate/context/invalid/server/HTTP_n and retain Retry-After plus request-id headers.",
        "pi-ai terminal errors are text-classified into AUTH/QUOTA/RATE_LIMIT/INVALID_REQUEST/SERVER/TIMEOUT/TRANSPORT/PI_AI_ERROR, with stream truncation treated as TRANSPORT.",
        "NIM uses the pi-ai OpenAI-compatible behavior in the TypeScript oracle; no live NIM error corpus was present in the inspected sources.",
        "Rust ProviderErrorKind is smaller: Configuration/Auth/Quota/RateLimit/ContextLength/InvalidRequest/Server/Network/Timeout/Parse/EmptyResponse/Cancelled. It preserves status/retry_after but intentionally omits provider message text and has no request id/offload count.",
        "partial",
        "Either map Rust error kinds losslessly into canonical failures at an adapter boundary or extend the Rust taxonomy; current shape cannot represent canonical diagnostics.",
        [
            ev(f"{TS}/packages/llm/llm/src/types.ts", "47-66", "canonical failure shape"),
            ev(f"{TS}/packages/llm/llm/src/error.ts", "17-74", "failure code taxonomy"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/transport.ts", "34-55", "DeepSeek provider error classification/request id/retry-after"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/stream.ts", "34-76", "pi-ai error text classification"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/error.rs", "6-40", "Rust error enum and struct"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/tests.rs", "144-145", "Rust test verifies provider message is not exposed"),
        ],
    ),
    row(
        "cancellation", "lifecycle", "caller cancellation and stream teardown",
        "GenerateOptions.signal is caller cancellation. LlmRuntime converts adapter failure to terminal aborted finish when signal aborted; BlockAssembler interruptedBlocks retains only non-whitespace text/reasoning and no tool calls.",
        "Direct DeepSeek merges caller cancellation, stream consumer abort, idle watchdog, and credential revocation; caller abort becomes LlmError ABORTED upstream and terminal aborted downstream.",
        "pi-ai merges caller and consumer abort signals, applies an idle watchdog, aborts SDK termination when consumption stops, and classifies caller abort as ABORTED.",
        "NIM cancellation follows the same pi-ai OpenAI-compatible signal path in TypeScript.",
        "Rust CancellationToken is selected during open, body streaming, and backoff; cancellation yields Err(Cancelled) and then stream termination. Dropping the stream releases the request without a background task.",
        "partial",
        "Rust cancellation transport is solid, but canonical terminal aborted finish and interrupted-message assembly semantics are not present.",
        [
            ev(f"{TS}/packages/llm/llm/src/index.ts", "1169-1178", "canonical aborted finish normalization"),
            ev(f"{TS}/packages/llm/llm/src/assembler.ts", "162-179", "interrupted blocks omit tool calls"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/adapter.ts", "70-94", "DeepSeek caller/consumer/watchdog cancellation"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/adapter.ts", "103-107", "credential revocation merges into request signal"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/adapter.ts", "438-443", "pi-ai caller/consumer/idle watchdog signals"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/adapter.ts", "492-510", "pi-ai consumer-stop abort and caller-abort classification"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions.rs", "115-123", "drop stream releases request"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/tests.rs", "210-232", "Rust cancellation interrupts open/body/backoff"),
        ],
    ),
    row(
        "retry", "lifecycle", "retry ownership",
        "Harness policy is provider-owned resolved retry policy; adapters do not independently retry ordinary model attempts. Retry-choice codes include EMPTY_RESPONSE, MALFORMED_RESPONSE, QUOTA, RATE_LIMIT, SERVER, STREAM_CLOSED, TIMEOUT, TRANSPORT.",
        "Direct DeepSeek adapter has no ordinary response retry loop; Files upload has bounded recovery. Plugin config supplies retryPolicy.",
        "pi-ai adapter forces SDK maxRetries=0 because the agent recovery layer owns visible attempts.",
        "NIM through pi-ai inherits no SDK retry in the TypeScript adapter.",
        "Rust chat_completions itself retries transient errors up to five times but only before the first published event, with exponential backoff/jitter and Retry-After capped by max_delay.",
        "divergent",
        "Decide explicitly whether Rust transport retry is temporary. It conflicts with the oracle's visible recovery ownership if exposed as the final adapter behavior.",
        [
            ev(f"{TS}/packages/llm/llm/src/error.ts", "17-80", "retry-choice failure codes"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/adapter.ts", "149-166", "pi-ai adapter maxRetries=0 because recovery layer owns attempts"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/types.ts", "83-85", "DeepSeek connection carries resolved retry policy"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions.rs", "35-64", "Rust retry policy and backoff"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/tests.rs", "156-208", "Rust retries only before publication"),
        ],
    ),
    row(
        "deepseek-route-shape", "providers", "official DeepSeek direct route",
        "The first-party DeepSeek adapter is an Anthropic Messages subset route, not merely an OpenAI-compatible endpoint. It uses /messages, anthropic-version, optional beta headers, x-api-key auth, DeepSeek harness user/session headers, and DeepSeek-specific thinking/files/tool-change extensions.",
        "Built-in advisory catalog: deepseek-flash (DeepSeek-V4.1-Flash, 1,048,576 context, text+image, in-history system updates, addition-only tool updates) and deepseek-v4-pro (text-only metadata in default catalog).",
        "A separate pi-ai catalog provider id deepseek uses OpenAI Chat Completions at https://api.deepseek.com with DEEPSEEK_API_KEY. These are distinct routes/behaviors.",
        "NIM DeepSeek V4.1 Flash is an NVIDIA-hosted OpenAI-completions model and must not be conflated with the official direct Messages route.",
        "Rust currently implements only generic OpenAI Chat Completions; no /anthropic/messages direct DeepSeek wire implementation exists.",
        "missing",
        "A Rust port must implement two separate provider paths or consciously scope one out; treating official DeepSeek as generic chat/completions would drop signed thinking replay, Files images, tool updates, and DeepSeek Messages errors.",
        [
            ev(f"{TS}/packages/llm/llm-deepseek/src/wire-types.ts", "1-41", "direct DeepSeek Messages subset"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/models.ts", "8-23", "built-in DeepSeek catalog"),
            ev(f"{TS}/packages/llm/llm-deepseek-api-key/src/index.ts", "49-67", "official API-key auth uses x-api-key and missing-credential diagnostics"),
            ev(f"{PI}/dist/providers/deepseek.js", "5-13", "pi-ai DeepSeek provider is openai-completions"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions.rs", "1-8", "Rust client is OpenAI Chat Completions"),
        ],
    ),
    row(
        "nvidia-nim-seam", "providers", "NVIDIA NIM/OpenAI-compatible route",
        "TypeScript pi-ai supports an nvidia catalog provider as OpenAI-completions. Provider data uses NVIDIA_API_KEY and endpoint https://integrate.api.nvidia.com/v1.",
        "Not the direct DeepSeek Messages path.",
        "NIM is one OpenAI-compatible provider profile. DeepSeek V4.1 Flash has explicit compat: no store, no developer role, no reasoning effort, max_tokens, no long cache retention, no strict mode, reasoning_content required on assistant replay, deepseek thinking format.",
        "The same entry declares NVCF-POLL-SECONDS=3600, text+image input, contextWindow 1,000,000, maxTokens 384,000, and high/max thinking levels. These are catalog facts, not live endpoint verification.",
        "Rust comment/test show endpoint joining and NVIDIA_NIM_API_KEY configuration but explicitly call the seam unverified. The env var differs from the TypeScript catalog's NVIDIA_API_KEY.",
        "partial",
        "Resolve the credential-env discrepancy deliberately. Treat all live NIM behavior as unverified until real endpoint tests exist; port the explicit compat table rather than relying on generic OpenAI assumptions.",
        [
            ev(f"{TS}/packages/llm/llm-pi-ai/src/provider-data.generated.ts", "32", "TypeScript provider data NVIDIA_API_KEY and endpoint"),
            ev(f"{PI}/dist/providers/nvidia.js", "5-13", "pi-ai NVIDIA provider auth/api"),
            ev(f"{PI}/dist/providers/data/nvidia.json", "1", "NVIDIA DeepSeek V4.1 Flash generated catalog entry"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions.rs", "1-8", "Rust NIM seam unverified"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/tests.rs", "251-265", "Rust NIM endpoint join test uses NVIDIA_NIM_API_KEY"),
        ],
        "unverified-live-provider",
    ),
    row(
        "openai-compat-quirks", "providers", "OpenAI-compatible compatibility switches",
        "pi-ai does not treat OpenAI-compatible as uniform: compat switches cover store, developer role, reasoning effort, streaming usage/finish reason, max token field, tool result name, assistant-after-tool, reasoning representation, strict mode, cache retention, mid-conversation system/tool updates, and provider-specific thinking formats.",
        "DeepSeek direct does not use this OpenAI-compat layer.",
        "Auto-detection marks NVIDIA non-standard: no store, no developer role, no reasoning effort, max_tokens, no long cache retention; DeepSeek-specific endpoints use thinkingFormat=deepseek and reasoning_content replay. Model compat can override detection.",
        "NIM DeepSeek V4.1 Flash pins the key overrides in generated catalog data.",
        "Rust client has no compat profile model; it blindly accepts caller body and parses a fixed delta subset.",
        "missing",
        "Represent compat as data per provider/model before adding more OpenAI-compatible endpoints; otherwise gateway quirks will be invisible and untestable.",
        [
            ev(f"{TS}/packages/llm/llm-pi-ai/src/config.ts", "132-140", "profile compat switches shape"),
            ev(f"{PI}/dist/api/openai-completions.js", "1226-1314", "OpenAI-compatible auto-detection quirks including NVIDIA"),
            ev(f"{PI}/dist/providers/data/nvidia.json", "1", "NVIDIA catalog compat overrides"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions.rs", "115-127", "Rust accepts raw JSON body without compat schema"),
        ],
    ),
    row(
        "sse-framing", "streaming", "SSE framing and malformed streams",
        "Canonical adapters must not treat unterminated tails as complete events; malformed JSON/type mismatches are MALFORMED_RESPONSE and provider error frames map into normalized failure.",
        "DeepSeek uses eventsource-parser, pulses idle watchdog on events/comments, validates JSON object and frame/event type consistency, and throws providerError for error frames.",
        "pi-ai SDK normalizes OpenAI-compatible SSE into assistant events; missing finish_reason is an error unless compat says finish reasons unsupported.",
        "NIM follows OpenAI-compatible SSE behavior but live framing edge cases are not verified in sources.",
        "Rust uses eventsource-stream, ignores frames after [DONE] by breaking, treats truncated EOF before finish as Network, invalid complete JSON as Parse, and in-band error objects as classified provider errors.",
        "partial",
        "Rust low-level framing exists, but canonical error code mapping and watchdog/activity semantics are not equivalent.",
        [
            ev(f"{TS}/packages/llm/llm-deepseek/src/sse.ts", "8-28", "DeepSeek SSE parsing validation"),
            ev(f"{PI}/dist/api/openai-completions.js", "485-494", "OpenAI-compatible missing finish_reason handling"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/stream.rs", "100-213", "Rust SSE decoding loop"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions/tests.rs", "67-83", "Rust malformed/truncated/in-band error expectations"),
        ],
    ),
    row(
        "request-headers-auth", "transport", "authentication and attribution headers",
        "Every provider HTTP request must include Harness attribution headers; adapters may add provider auth/session/user headers.",
        "Official DeepSeek auth uses x-api-key for API-key credentials; requests include attribution, anthropic-version, optional beta, harness user id/session id, and compaction marker headers.",
        "pi-ai request-level apiKey override is highest priority; configured profile headers are merged then Harness attribution is enforced after contributor headers. NVIDIA catalog auth reads NVIDIA_API_KEY in TypeScript.",
        "NVIDIA/NIM bearer auth in pi-ai is NVIDIA_API_KEY; Rust seam currently reads the env named by ChatConfig.api_key_env and sends Authorization: Bearer.",
        "Rust sends Authorization Bearer and Accept text/event-stream. It does not send Harness attribution, user/session/purpose, provider-compat, or NVIDIA-specific catalog headers unless caller somehow supplies them outside the fixed header path; body cannot add headers.",
        "partial",
        "Add a header provider seam and attribution enforcement. Resolve NVIDIA_API_KEY vs NVIDIA_NIM_API_KEY intentionally.",
        [
            ev(f"{TS}/packages/llm/llm/src/index.ts", "184-189", "every provider HTTP request must include attribution headers"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/adapter.ts", "150-161", "DeepSeek direct headers"),
            ev(f"{TS}/packages/llm/llm-deepseek-api-key/src/index.ts", "49-56", "official API-key headers use x-api-key"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/adapter.ts", "249-276", "pi-ai header preparation and attribution enforcement"),
            ev(f"{PI}/dist/providers/nvidia.js", "5-13", "NVIDIA auth env in pi-ai"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions.rs", "137-159", "Rust fixed auth/accept/json request"),
        ],
    ),
    row(
        "model-metadata", "catalog", "model/provider metadata",
        "Canonical metadata includes provider/id/name/description/inputModalities/badge, exact contextWindow, defaultMaxTokens, reasoning efforts, systemPromptUpdate, toolUpdate.",
        "Direct DeepSeek resolves uncatalogued models as text-only and uses configured context/defaultMaxTokens plus reasoning efforts.",
        "pi-ai catalog/model profiles expose input modalities, contextWindow, maxTokens, compat and thinking maps.",
        "NVIDIA catalog supplies these facts for hosted models, including DeepSeek V4.1 Flash.",
        "Rust ChatConfig contains only base_url/model/api_key_env/retry/read_timeout. No catalog or capability metadata exists.",
        "missing",
        "Implement model catalog/capability resolution before admitting images, reasoning controls, or dynamic tools.",
        [
            ev(f"{TS}/packages/llm/llm/src/types.ts", "368-465", "canonical model metadata and capability fields"),
            ev(f"{TS}/packages/llm/llm-deepseek/src/model-info.ts", "64-103", "DeepSeek exact model resolution"),
            ev(f"{TS}/packages/llm/llm-pi-ai/src/config.ts", "337-359", "pi-ai model profile fields"),
            ev(f"{RS}/rust/crates/llm/llm/src/chat_completions.rs", "25-33", "Rust ChatConfig fields"),
        ],
    ),
    row(
        "target-unit-placeholders", "target-state", "migration crate implementation state",
        "TypeScript oracle has complete core LLM, direct DeepSeek, and pi-ai adapter implementations.",
        "Direct DeepSeek oracle implementation exists.",
        "pi-ai oracle implementation exists.",
        "NVIDIA/NIM oracle facts are catalog/config behavior, not live verification.",
        "In the target checkout, rust/crates/llm/llm/src/units/u085a,u085b,u085c and llm-deepseek/llm-pi-ai unit modules are placeholders saying to replace with implementation. The only substantive inspected LLM code is chat_completions.rs outside those unit directories.",
        "missing",
        "Do not mistake the generic transport spike for completion of the owned migration units.",
        [
            ev(f"{RS}/rust/crates/llm/llm/src/units/u085a/mod.rs", "1-3", "core llm unit placeholder"),
            ev(f"{RS}/rust/crates/llm/llm-deepseek/src/units/u087a/mod.rs", "1-3", "deepseek unit placeholder"),
            ev(f"{RS}/rust/crates/llm/llm-pi-ai/src/units/u084a/mod.rs", "1-3", "pi-ai unit placeholder"),
            ev(f"{RS}/rust/crates/llm/llm/src/lib.rs", "1-8", "chat_completions module is separate from units"),
        ],
    ),
]

matrix = {
    "schema_version": 1,
    "lane": "llm-provider-stream-schema-matrix",
    "generated_by": "build_matrix.py in this directory; source evidence was read manually from the cited checkouts",
    "scope": "Inventory of Harness canonical LLM schemas, direct DeepSeek Messages behavior, pi-ai/OpenAI-compatible behavior, NVIDIA/NIM facts, token usage, files/images, tools, errors, replay, and cancellation. No production code was modified and no builds were run.",
    "verification_legend": {
        "verified-source": "directly stated or implemented in a cited source file",
        "inference": "derived from multiple cited facts; not a live-provider observation",
        "unverified-live-provider": "catalog/config/source fact only; no live endpoint test performed",
    },
    "source_roots": {
        "typescript_oracle": TS,
        "pi_ai_dependency": PI,
        "rust_target_readonly": RS,
    },
    "canonical_schema": canonical_schema,
    "provider_schemas": provider_schemas,
    "rows": rows,
    "critical_findings": [
        {
            "severity": "high",
            "finding": "Official direct DeepSeek is a DeepSeek subset of Anthropic Messages (/anthropic/messages), not the same wire protocol as pi-ai/OpenAI Chat Completions or NVIDIA NIM.",
            "verification": "verified-source",
        },
        {
            "severity": "high",
            "finding": "The target Rust implementation is a raw-JSON OpenAI Chat Completions transport subset. It lacks canonical content/message types, provider/model catalogs, files/images, tool-update projection, replay metadata, canonical terminal error chunks, and the direct DeepSeek Messages protocol.",
            "verification": "verified-source",
        },
        {
            "severity": "high",
            "finding": "Rust NIM support is explicitly documented as a configuration seam, not a verified NIM route; TypeScript catalog uses NVIDIA_API_KEY while the Rust seam test uses NVIDIA_NIM_API_KEY.",
            "verification": "verified-source",
        },
        {
            "severity": "medium",
            "finding": "pi-ai/OpenAI-compatible behavior is compatibility-table driven. NVIDIA is non-standard in several respects, and DeepSeek V4.1 Flash on NVIDIA has explicit max_tokens/deepseek-thinking/reasoning_content replay constraints.",
            "verification": "verified-source",
        },
        {
            "severity": "medium",
            "finding": "Canonical token accounting is disjoint uncached input plus cache-read/write. Rust currently parses only prompt/completion/total and cannot implement that accounting.",
            "verification": "verified-source",
        },
        {
            "severity": "medium",
            "finding": "The TypeScript pi-ai adapter's mapUsage currently does not copy pi-ai's reasoning token breakdown into canonical reasoningTokens even though pi-ai parses it; output already includes reasoning tokens.",
            "verification": "verified-source",
        },
    ],
}


def write_json() -> None:
    (OUT / "schema-matrix.json").write_text(json.dumps(matrix, indent=2, sort_keys=False) + "\n", encoding="utf-8")


def cite_text(evidence: list[dict[str, str]]) -> str:
    return "; ".join(f"{item['path']}:{item['lines']}" for item in evidence)


def write_csv() -> None:
    fields = [
        "id",
        "category",
        "feature",
        "oracle_behavior",
        "deepseek_messages_wire",
        "pi_ai_openai_compatible_wire",
        "nvidia_nim_behavior",
        "rust_target_observed",
        "rust_parity",
        "migration_implication",
        "verification",
        "evidence",
    ]
    with (OUT / "schema-matrix.csv").open("w", newline="", encoding="utf-8") as fh:
        writer = csv.DictWriter(fh, fieldnames=fields)
        writer.writeheader()
        for item in rows:
            writer.writerow({key: cite_text(item["evidence"]) if key == "evidence" else item[key] for key in fields})


def main() -> None:
    write_json()
    write_csv()


if __name__ == "__main__":
    main()
