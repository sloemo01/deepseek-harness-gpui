#!/usr/bin/env python3
"""Build the standalone SDK/ACP compatibility inventory and fixture catalog.

This provenance utility reads only the TypeScript/Python oracle checkout. Its
outputs are self-contained JSON artifacts consumed by validate_inventory.py and
by a future Rust validation harness.
"""
from __future__ import annotations

import json
from pathlib import Path
from typing import Any

ORACLE = Path("/Users/devin/repos/deepseek-harness")
ACP_SCHEMA = ORACLE / "node_modules/.pnpm/@agentclientprotocol+sdk@1.4.0_zod@4.6.6/node_modules/@agentclientprotocol/sdk/schema/schema.json"
OUT = Path(__file__).resolve().parent


def ev(path: str, lines: str, symbol: str, fact: str) -> dict[str, str]:
    return {"path": path, "lines": lines, "symbol": symbol, "fact": fact}


def method(method: str, direction: str, params: dict[str, Any], result: dict[str, Any] | None, evidence: list[dict[str, str]], notes: list[str] | None = None) -> dict[str, Any]:
    return {
        "method": method,
        "direction": direction,
        "params": params,
        "result": result,
        "notes": notes or [],
        "evidence": evidence,
    }


def sdk_methods() -> list[dict[str, Any]]:
    t = "packages/sdk/protocol/src/types.ts"
    s = "packages/sdk/server/src/server.ts"
    qc = "packages/sdk/server/src/query-content.ts"
    return [
        method("initialize", "client->server request", {
            "required": {"cwd": "string", "provider": "string", "model": "string"},
            "optional": {"approvalRequests": "boolean", "reasoningEffort": "non-empty string", "maxTokens": "positive safe integer", "capabilities.userQuestions": "boolean"},
        }, {"required": {"serverInfo.name": "string", "serverInfo.version": "string"}, "stableServerName": "deepseek-harness-sdk-runtime"}, [
            ev(t, "17-33,64-68", "InitializeParams/InitializeResult", "handshake fields and stable server identity"),
            ev(s, "282-331", "HarnessSdkJsonRpcServer.initialize", "runtime validation, route resolution, identity deepseek-harness-sdk-runtime version 0.0.1"),
        ], ["Reinitialization is unsupported by the server class documentation."]),
        method("session/prompt", "client->server request", {
            "required": {"sessionId": "string", "contentBlocks": "array of SdkPromptContentBlock"},
            "optional": {"timeZone": "UTC or IANA Area/Location string"},
        }, {"required": {"messageId": "string"}}, [
            ev(t, "70-98", "SessionPromptParams/SessionPromptResult", "prompt params and durable enqueue receipt"),
            ev(s, "341-360", "HarnessSdkJsonRpcServer.prompt", "unknown session lazily creates it; prompt is queued without command routing"),
        ]),
        method("session/query", "client->server request", {
            "required": {"sessionId": "non-empty string", "contentBlocks": "non-empty array"},
            "optional": {"timeZone": "UTC or IANA Area/Location string"},
            "serverUnknownParameterPolicy": "only sessionId, contentBlocks, timeZone are accepted",
        }, {"oneOf": [{"kind": "prompt", "messageId": "string"}, {"kind": "command", "execution": "CommandExecution"}]}, [
            ev(t, "100-118", "SessionQueryParams/SessionQueryResult", "routed input result union"),
            ev(s, "371-415,618-630", "query/handleRequest", "slash command routing and parameter validation"),
            ev(qc, "12-52,62-74", "queryContent/queryCommandImages", "non-empty blocks, strict text and encoded-image shapes, command image restrictions"),
            ev("packages/sdk/server/src/query-input.ts", "14-27", "queryCommand", "only compact without arguments, permission with arguments, plan, and goal are routed as native commands"),
        ], ["A recognized native command never falls back to a prompt; command completion is later correlated through session.query.completed.", "A routed command may contain only its one command text block plus encoded image blocks; attachment-ref images or extra text reject."]),
        method("session/resume", "client->server request", {
            "required": {"sessionId": "non-empty string"},
            "optional": {"permissionMode": "non-empty string"},
            "serverUnknownParameterPolicy": "unknown keys are TypeError",
        }, {"required": {}, "emptyObject": True}, [
            ev(t, "122-128,220", "SessionResumeParams/HarnessSdkRequestMap", "resume params and empty result"),
            ev(s, "427-446,631-644", "resume/handleRequest", "missing, unreadable, occupied, reminder-owned, or subagent sessions reject; never creates replacement"),
        ]),
        method("session/wait", "client->server request", {"required": {"sessionId": "string"}}, {"required": {}, "emptyObject": True}, [
            ev(t, "130-134,221", "SessionWaitParams", "wait never creates a session"),
            ev(s, "455-471,645-649", "wait/handleRequest", "waits for root and managed descendants; live unsuperseded failure rejects"),
        ]),
        method("session/working-directory/get", "client->server request", {"required": {"sessionId": "non-empty string"}}, {"required": {"cwd": "absolute directory string"}}, [
            ev(t, "136-152,222", "SessionWorkingDirectoryParams/Result", "working-directory read shape"),
            ev(s, "525-528,650-657", "getWorkingDirectory/handleRequest", "unknown id creates the session; missing directory recovers to origin"),
        ]),
        method("session/working-directory/set", "client->server request", {"required": {"sessionId": "non-empty string", "path": "string"}}, {"required": {"cwd": "validated absolute directory string"}}, [
            ev(t, "142-152,223", "SessionWorkingDirectorySetParams/Result", "working-directory set shape"),
            ev(s, "535-538,658-660", "setWorkingDirectory/handleRequest", "relative paths resolve against current effective directory; write boundary follows it"),
        ]),
        method("shutdown", "client->server request", {"required": {}, "paramsMayBeOmittedOrEmptyObject": True}, {"required": {}, "emptyObject": True}, [
            ev(t, "224", "HarnessSdkRequestMap.shutdown", "shutdown has undefined params and empty-object result"),
            ev(s, "553-600,661-662", "shutdown/performShutdown", "server drains owned agents, commands, adapters, and subscriptions"),
        ]),
    ]


def sdk_reverse_and_notifications() -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    t = "packages/sdk/protocol/src/types.ts"
    s = "packages/sdk/server/src/server.ts"
    uq = "packages/sdk/server/src/user-questions.ts"
    reverse = [
        method("approval/request", "server->client request", {
            "required": {"sessionId": "string", "toolName": "string"},
            "optional": {"callId": "string", "reason": "string"},
        }, {"required": {"outcome": "allowed-once | rejected | cancelled"}}, [
            ev(t, "227-248", "ApprovalRequestParams/Result", "one-shot approval decision vocabulary"),
            ev(s, "177-194", "approval/request listener", "server validates exact outcome strings before returning them"),
        ], ["Sent only when initialize params approvalRequests is true and the server owns the requesting agent/root."]),
        method("user-question/ask", "server->client request", {
            "required": {"requestId": "non-empty string", "sessionId": "string", "questions": "non-empty AskUserQuestionItem array"},
        }, {"oneOf": [{"answers": "one answer per original question id"}, {"cancelled": True}]}, [
            ev(t, "35-62", "SdkUserQuestionRequest/Result", "host question request/result envelope"),
            ev(uq, "34-56,60-78", "SdkUserQuestionBridge/parseHostAnswer", "server-minted UUID requestId, cancellation, exact-once answer validation"),
        ]),
    ]
    notifications = [
        method("user-question.cancelled", "server->client notification", {"required": {"requestId": "string", "sessionId": "string"}}, None, [
            ev(t, "51-62,199-213", "SdkUserQuestionCancelled/NotificationMap", "late answers are ignored after cancellation"),
            ev(uq, "39-46", "cancelled callback", "runtime emits cancellation tied to the original requestId"),
        ]),
        method("session.event", "server->client notification", {"required": {"sessionId": "string", "event": "full SessionEvent envelope"}}, None, [
            ev(t, "157-163,199-213", "SessionEventNotification", "full session-log event streamed as recorded"),
            ev(s, "218-226", "session/event listener", "every session event is forwarded; clients scope/filter locally"),
        ]),
        method("session.status", "server->client notification", {"required": {"sessionId": "string", "status": "idle | running"}}, None, [
            ev(t, "165-171,199-213", "SessionStatusNotification", "whole-agent lifecycle state"),
            ev(s, "245-247", "agent/status listener", "forwarded for every agent"),
        ]),
        method("session.query.completed", "server->client notification", {"required": {"sessionId": "string", "commandId": "non-empty string", "finalResponse": "string", "finishReason": "non-empty string"}}, None, [
            ev(t, "199-213", "HarnessSdkNotificationMap", "command activity completion payload"),
            ev("packages/sdk/client/src/api.ts", "275-288", "HarnessSession.run command branch", "TypeScript client validates command identity/result and requires command/done lifecycle"),
            ev("packages/sdk/server/src/query-activity.ts", "130-158", "QueryActivity.check/finish", "server synthesizes completion after native result plus input/goal quiescence; finishReason is nonempty and finalResponse may be empty"),
        ]),
        method("subagent.started", "server->client notification", {"required": {"parentSessionId": "string", "childSessionId": "string"}}, None, [
            ev(t, "173-179,199-213", "SubagentStartedNotification", "parent/child lineage edge"),
            ev(s, "248-256", "session/created listener", "only subagent-origin sessions with parentSession emit this edge"),
        ]),
        method("subagent.finished", "server->client notification", {"required": {"provider": "string", "agentId": "string", "parentSessionId": "string", "childSessionId": "string", "status": "ok | error", "stopReason": "SubagentStopReason"}, "optional": {"lastAssistantMessage": "ContentBlock[]"}}, None, [
            ev(t, "181-197,199-213", "SubagentFinishedNotification", "in-process subagent completion payload"),
            ev(s, "257-274", "subagent/end listener", "remote runs are not reported; status maps completed and optionally max-tokens to ok"),
        ]),
    ]
    return reverse, notifications


def fixture_catalog() -> dict[str, Any]:
    def frame(fid: str, protocol: str, direction: str, method: str | None, frame: dict[str, Any], checks: list[str], notes: str = "") -> dict[str, Any]:
        return {"id": fid, "protocol": protocol, "direction": direction, "method": method, "frame": frame, "checks": checks, "notes": notes}

    fixtures = [
        frame("sdk.initialize.request", "dsh-sdk", "client->server", "initialize", {"jsonrpc": "2.0", "id": "req_00000000000000000000000000000001", "method": "initialize", "params": {"cwd": "/workspace", "provider": "deepseek-official", "model": "deepseek-v4-flash", "approvalRequests": True, "capabilities": {"userQuestions": True}}}, ["valid"], "TypeScript high-level clients add capabilities.userQuestions when an answerer exists; Python does the same."),
        frame("sdk.initialize.response", "dsh-sdk", "server->client", None, {"jsonrpc": "2.0", "id": "req_00000000000000000000000000000001", "result": {"serverInfo": {"name": "deepseek-harness-sdk-runtime", "version": "0.0.1"}}}, ["valid", "server_identity"]),
        frame("sdk.prompt.text_image.request", "dsh-sdk", "client->server", "session/prompt", {"jsonrpc": "2.0", "id": "req_2", "method": "session/prompt", "params": {"sessionId": "session-a", "timeZone": "Europe/London", "contentBlocks": [{"type": "text", "text": "inspect this"}, {"type": "image", "data": "AQID", "mimeType": "image/png", "name": "pixel.png"}]}}, ["valid", "canonical_base64"]),
        frame("sdk.prompt.response", "dsh-sdk", "server->client", None, {"jsonrpc": "2.0", "id": "req_2", "result": {"messageId": "msg-1"}}, ["valid"]),
        frame("sdk.query.prompt.response", "dsh-sdk", "server->client", None, {"jsonrpc": "2.0", "id": "req_3", "result": {"kind": "prompt", "messageId": "msg-2"}}, ["valid"]),
        frame("sdk.query.command_success.response", "dsh-sdk", "server->client", None, {"jsonrpc": "2.0", "id": "req_4", "result": {"kind": "command", "execution": {"commandId": "cmd-1", "result": {"kind": "success", "text": "done", "sourceEventSeq": 3}}}}, ["valid", "command_execution"]),
        frame("sdk.query.command_error.response", "dsh-sdk", "server->client", None, {"jsonrpc": "2.0", "id": "req_5", "result": {"kind": "command", "execution": {"commandId": "cmd-2", "result": {"kind": "error", "text": "unsupported"}}}}, ["valid", "command_execution"]),
        frame("sdk.query.command_null_optional.invalid", "dsh-sdk", "server->client", None, {"jsonrpc": "2.0", "id": "req_6", "result": {"kind": "command", "execution": {"commandId": "cmd-3", "result": {"kind": "success", "text": None}}}}, ["invalid"], "Optional command fields must be omitted rather than null for both client implementations."),
        frame("sdk.notification.session_event.assistant", "dsh-sdk", "server->client", "session.event", {"jsonrpc": "2.0", "method": "session.event", "params": {"sessionId": "session-a", "event": {"type": "assistant/message", "seq": 9, "time": 1700000000000, "surfaceOp": "append", "data": {"turn": 1, "step": 1, "message": {"id": "assistant-1", "role": "assistant", "source": {"kind": "model", "provider": "mock", "model": "mock"}, "content": [{"type": "text", "text": "hello"}]}, "stream": [], "usage": {"inputTokens": 1, "outputTokens": 1, "totalTokens": 2}}}}}, ["valid", "session_event"], "Assistant events embed provider stream and can carry usage; content blocks require type tags."),
        frame("sdk.notification.session_status_idle", "dsh-sdk", "server->client", "session.status", {"jsonrpc": "2.0", "method": "session.status", "params": {"sessionId": "session-a", "status": "idle"}}, ["valid"]),
        frame("sdk.notification.query_completed", "dsh-sdk", "server->client", "session.query.completed", {"jsonrpc": "2.0", "method": "session.query.completed", "params": {"sessionId": "session-a", "commandId": "cmd-1", "finalResponse": "done", "finishReason": "completed"}}, ["valid"]),
        frame("sdk.notification.subagent_finished", "dsh-sdk", "server->client", "subagent.finished", {"jsonrpc": "2.0", "method": "subagent.finished", "params": {"provider": "mock", "agentId": "child-1", "parentSessionId": "session-a", "childSessionId": "child-1", "status": "ok", "stopReason": "completed", "lastAssistantMessage": [{"type": "text", "text": "child done"}]}}, ["valid"]),
        frame("sdk.reverse.approval_request", "dsh-sdk", "server->client", "approval/request", {"jsonrpc": "2.0", "id": "server-1", "method": "approval/request", "params": {"sessionId": "session-a", "toolName": "shell", "callId": "call-1", "reason": "writes files"}}, ["valid"]),
        frame("sdk.reverse.approval_response", "dsh-sdk", "client->server", None, {"jsonrpc": "2.0", "id": "server-1", "result": {"outcome": "allowed-once"}}, ["valid", "approval_result"]),
        frame("sdk.reverse.user_question", "dsh-sdk", "server->client", "user-question/ask", {"jsonrpc": "2.0", "id": "server-2", "method": "user-question/ask", "params": {"requestId": "question-1", "sessionId": "session-a", "questions": [{"id": "q1", "question": "Continue?", "options": [{"label": "Yes"}, {"label": "No"}]}]}}, ["valid"]),
        frame("sdk.reverse.user_question_answer", "dsh-sdk", "client->server", None, {"jsonrpc": "2.0", "id": "server-2", "result": {"answers": [{"id": "q1", "selected": ["Yes"]}]}}, ["valid", "user_question_answer"]),
        frame("sdk.reverse.user_question_cancel_answer", "dsh-sdk", "client->server", None, {"jsonrpc": "2.0", "id": "server-2", "result": {"cancelled": True}}, ["valid", "user_question_cancelled"], "Dismissal is explicit and never means approval."),
        frame("sdk.error.method_not_found", "dsh-sdk", "server->client", None, {"jsonrpc": "2.0", "id": "req_x", "error": {"code": -32601, "message": "method not found: unknown"}}, ["valid", "jsonrpc_error"]),
        frame("acp.initialize.request", "acp", "client->agent", "initialize", {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": 1, "clientCapabilities": {"fs": {"readTextFile": False, "writeTextFile": False}, "terminal": False}, "clientInfo": {"name": "fixture-client", "version": "0"}}}, ["valid"]),
        frame("acp.initialize.response", "acp", "agent->client", None, {"jsonrpc": "2.0", "id": 1, "result": {"protocolVersion": 1, "agentInfo": {"name": "deepseek-harness-acp", "version": "0.0.1"}, "agentCapabilities": {"mcpCapabilities": {"http": True}, "promptCapabilities": {"image": True, "audio": False, "embeddedContext": False}, "sessionCapabilities": {"close": {}, "list": {}, "resume": {}}}, "authMethods": []}}, ["valid", "acp_capabilities"], "Image is dynamic: true only when attachments, route, and model image modality all resolve; otherwise false."),
        frame("acp.session_new.request", "acp", "client->agent", "session/new", {"jsonrpc": "2.0", "id": 2, "method": "session/new", "params": {"cwd": "/workspace", "mcpServers": []}}, ["valid"]),
        frame("acp.session_new.response", "acp", "agent->client", None, {"jsonrpc": "2.0", "id": 2, "result": {"sessionId": "acp-session-1", "configOptions": []}}, ["valid"]),
        frame("acp.session_new.additional_directories.invalid", "acp", "client->agent", "session/new", {"jsonrpc": "2.0", "id": 3, "method": "session/new", "params": {"cwd": "/workspace", "additionalDirectories": ["/extra"], "mcpServers": []}}, ["invalid", "invalid_params"], "The bridge rejects any non-empty additionalDirectories array even though ACP schema admits it."),
        frame("acp.prompt.text.request", "acp", "client->agent", "session/prompt", {"jsonrpc": "2.0", "id": 4, "method": "session/prompt", "params": {"sessionId": "acp-session-1", "prompt": [{"type": "text", "text": "hello"}]}}, ["valid"]),
        frame("acp.prompt.image.request", "acp", "client->agent", "session/prompt", {"jsonrpc": "2.0", "id": 5, "method": "session/prompt", "params": {"sessionId": "acp-session-1", "prompt": [{"type": "image", "data": "AQID", "mimeType": "image/png"}]}}, ["valid_when_image_capability_true", "canonical_base64"]),
        frame("acp.prompt.image_ws_base64.invalid", "acp", "client->agent", "session/prompt", {"jsonrpc": "2.0", "id": 6, "method": "session/prompt", "params": {"sessionId": "acp-session-1", "prompt": [{"type": "image", "data": "AQID\n", "mimeType": "image/png"}]}}, ["invalid", "invalid_params"]),
        frame("acp.prompt.audio.invalid", "acp", "client->agent", "session/prompt", {"jsonrpc": "2.0", "id": 7, "method": "session/prompt", "params": {"sessionId": "acp-session-1", "prompt": [{"type": "audio", "data": "AQID", "mimeType": "audio/wav"}]}}, ["invalid", "invalid_params"]),
        frame("acp.prompt.empty.invalid", "acp", "client->agent", "session/prompt", {"jsonrpc": "2.0", "id": 8, "method": "session/prompt", "params": {"sessionId": "acp-session-1", "prompt": [{"type": "text", "text": "   "}]}}, ["invalid", "invalid_params"]),
        frame("acp.update.agent_message_chunk", "acp", "agent->client", "session/update", {"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "acp-session-1", "update": {"sessionUpdate": "agent_message_chunk", "messageId": "assistant-1", "content": {"type": "text", "text": "hello"}}}}, ["valid", "acp_update"]),
        frame("acp.update.agent_thought_chunk", "acp", "agent->client", "session/update", {"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "acp-session-1", "update": {"sessionUpdate": "agent_thought_chunk", "messageId": "assistant-1", "content": {"type": "text", "text": "thinking"}}}}, ["valid", "acp_update"]),
        frame("acp.update.tool_call", "acp", "agent->client", "session/update", {"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "acp-session-1", "update": {"sessionUpdate": "tool_call", "toolCallId": "call-1", "title": "shell", "kind": "other", "status": "in_progress", "rawInput": {"command": "echo hi"}}}}, ["valid", "acp_update"]),
        frame("acp.update.tool_call_update", "acp", "agent->client", "session/update", {"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "acp-session-1", "update": {"sessionUpdate": "tool_call_update", "toolCallId": "call-1", "status": "completed", "content": [{"type": "content", "content": {"type": "text", "text": "hi"}}]}}}, ["valid", "acp_update"]),
        frame("acp.update.usage", "acp", "agent->client", "session/update", {"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "acp-session-1", "update": {"sessionUpdate": "usage_update", "used": 7, "size": 1024}}}, ["valid", "acp_update"]),
        frame("acp.prompt.response.end_turn", "acp", "agent->client", None, {"jsonrpc": "2.0", "id": 4, "result": {"stopReason": "end_turn"}}, ["valid", "stop_reason"]),
        frame("acp.prompt.response.max_tokens", "acp", "agent->client", None, {"jsonrpc": "2.0", "id": 4, "result": {"stopReason": "max_tokens"}}, ["valid", "stop_reason"]),
        frame("acp.cancel.notification", "acp", "client->agent", "session/cancel", {"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": "acp-session-1"}}, ["valid"]),
        frame("acp.permission.request", "acp", "agent->client", "session/request_permission", {"jsonrpc": "2.0", "id": "agent-1", "method": "session/request_permission", "params": {"sessionId": "acp-session-1", "toolCall": {"toolCallId": "call-1"}, "options": [{"optionId": "allow-once", "name": "Allow once", "kind": "allow_once"}, {"optionId": "reject-once", "name": "Reject", "kind": "reject_once"}]}}, ["valid", "permission_exact_shape"]),
        frame("acp.permission.selected_response", "acp", "client->agent", None, {"jsonrpc": "2.0", "id": "agent-1", "result": {"outcome": {"outcome": "selected", "optionId": "allow-once"}}}, ["valid", "permission_result"], "ACP nests outcome; the bridge maps selected allow-once to DSH allowed-once and every other selected option to rejected."),
        frame("acp.permission.cancelled_response", "acp", "client->agent", None, {"jsonrpc": "2.0", "id": "agent-1", "result": {"outcome": {"outcome": "cancelled"}}}, ["valid", "permission_result"]),
        frame("acp.config.model_option", "acp", "agent->client", "session/update", {"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "acp-session-1", "update": {"sessionUpdate": "config_option_update", "configOptions": [{"id": "model", "name": "Model", "category": "model", "type": "select", "currentValue": "[\"mock\",\"mock\"]", "options": [{"group": "mock", "name": "Mock", "options": [{"value": "[\"mock\",\"mock\"]", "name": "Mock Reasoner"}]}]}, {"id": "reasoning_effort", "name": "Reasoning effort", "category": "thought_level", "type": "select", "currentValue": "high", "options": [{"value": "low", "name": "Low"}, {"value": "high", "name": "High"}]}]}}}, ["valid", "acp_update", "config_options"]),
        frame("acp.config.set_reasoning.request", "acp", "client->agent", "session/set_config_option", {"jsonrpc": "2.0", "id": 9, "method": "session/set_config_option", "params": {"sessionId": "acp-session-1", "configId": "reasoning_effort", "value": "low"}}, ["valid"]),
        frame("acp.session_list.response", "acp", "agent->client", None, {"jsonrpc": "2.0", "id": 10, "result": {"sessions": [{"sessionId": "session-abc", "cwd": "/workspace"}], "nextCursor": "WzE3MDAwMDAwMDAwMDAsInNlc3Npb24tYWJjIl0"}}, ["valid", "canonical_cursor"]),
        frame("acp.session_close.request", "acp", "client->agent", "session/close", {"jsonrpc": "2.0", "id": 11, "method": "session/close", "params": {"sessionId": "acp-session-1"}}, ["valid"]),
    ]
    return {"schemaVersion": 1, "fixtures": fixtures}


def main() -> None:
    schema = json.loads(ACP_SCHEMA.read_text())
    selected_defs = [
        "InitializeRequest", "InitializeResponse", "AuthenticateRequest", "AuthenticateResponse", "NewSessionRequest", "NewSessionResponse",
        "ResumeSessionRequest", "ResumeSessionResponse", "ListSessionsRequest", "ListSessionsResponse",
        "CloseSessionRequest", "CloseSessionResponse", "SetSessionConfigOptionRequest", "SetSessionConfigOptionResponse",
        "PromptRequest", "PromptResponse", "CancelNotification", "SessionNotification", "SessionUpdate",
        "RequestPermissionRequest", "RequestPermissionResponse", "ContentBlock", "TextContent", "ImageContent",
        "AudioContent", "ResourceLink", "EmbeddedResource", "McpServer", "McpServerStdio", "McpServerHttp",
        "SessionConfigOption", "SessionConfigSelect", "SessionConfigSelectOptions", "SessionConfigSelectGroup",
        "SessionConfigSelectOption", "ToolCall", "ToolCallUpdate", "ToolCallContent", "ContentChunk", "UsageUpdate",
        "ConfigOptionUpdate", "PermissionOption", "PermissionOptionKind", "RequestPermissionOutcome",
        "SelectedPermissionOutcome", "StopReason", "ProtocolVersion", "SessionId", "SessionInfo", "AgentCapabilities",
        "PromptCapabilities", "McpCapabilities", "SessionCapabilities",
    ]
    defs = schema["$defs"]
    missing = [name for name in selected_defs if name not in defs]
    if missing:
        raise SystemExit(f"missing ACP schema definitions: {missing}")
    def refs_in(value: Any) -> set[str]:
        found: set[str] = set()
        if isinstance(value, dict):
            ref = value.get("$ref")
            if isinstance(ref, str) and ref.startswith("#/$defs/"):
                found.add(ref.removeprefix("#/$defs/"))
            for child in value.values():
                found.update(refs_in(child))
        elif isinstance(value, list):
            for child in value:
                found.update(refs_in(child))
        return found

    closure = set(selected_defs)
    pending = list(selected_defs)
    while pending:
        name = pending.pop()
        for ref in sorted(refs_in(defs[name])):
            if ref not in defs:
                raise SystemExit(f"ACP schema reference target missing: {ref}")
            if ref not in closure:
                closure.add(ref)
                pending.append(ref)
    schema_extracts = {name: defs[name] for name in sorted(closure)}
    reverse, notifications = sdk_reverse_and_notifications()
    inventory: dict[str, Any] = {
        "schemaVersion": 1,
        "lane": "harness-sdk-acp-compat",
        "purpose": "Standalone extraction of TypeScript/Python SDK and ACP wire/type compatibility requirements for the Rust/GPUI rewrite validation harness.",
        "provenance": {
            "typescriptOracleCheckout": "/Users/devin/repos/deepseek-harness",
            "typescriptOracleCommit": "4b399c39a6d1479cd84ca591b4d7c88e24d38a96",
            "rewriteCheckoutCommitAtInspection": "0d376f500048e17aebc1cd098b1e34ea8d4f93a0",
            "acpSchemaPath": str(ACP_SCHEMA.relative_to(ORACLE)),
            "acpSchemaSha256": "7f77702b34e0a0558e77220e9007bf8ee161a976bb8ac5021aba1b7e7b2c5708",
            "ownershipEvidence": [
                ev("rust/migration/vm3-support/ownership/dsh-ownership-report.md", "3-6,17,22-23", "ownership report", "all implementation target_scope directories are owned; support work is harness/diff tooling"),
                ev("rust/migration/vm3-support/ownership/lanes.json", "39-51,727-764,5117-5145", "lane package entries", "ACP, SDK client/protocol/server, and Python SDK target scopes are owned implementation directories"),
            ],
        },
        "verifiedFacts": {
            "migrationScopes": [
                {"source": "packages/acp/acp", "crate": "dsh-acp-acp", "targetScope": "rust/crates/acp/acp/src/units/u006a", "loc": 1786},
                {"source": "packages/sdk/client", "crate": "dsh-sdk-client", "targetScope": "rust/crates/sdk/client/src/units/u011b", "loc": 1438},
                {"source": "packages/sdk/protocol", "crate": "dsh-sdk-protocol", "targetScope": "rust/crates/sdk/protocol/src/units/u004c", "loc": 577},
                {"source": "packages/sdk/server", "crate": "dsh-sdk-server", "targetScope": "rust/crates/sdk/server/src/units/u011c", "loc": 1274},
                {"source": "python/sdk", "targetScope": "rust/python/sdk/src/units/u018b"},
                {"source": "python/sdk-runtime", "targetScope": "rust/python/sdk-runtime/src/units/u018c"},
            ],
            "dshSdk": {
                "wire": {
                    "format": "newline-delimited JSON-RPC 2.0 over stdio byte streams",
                    "frameClassification": "id+method=request; id without method=response; method without id=notification",
                    "idTypesAcceptedByTransport": ["string", "number"],
                    "outboundIdShapeTypeScript": "req_ followed by 32 lowercase hexadecimal UUID digits",
                    "outboundIdShapePython": "canonical hyphenated UUID string",
                    "malformedLineBehavior": "malformed JSON lines are ignored; no parse-error response",
                    "paramsNormalization": "non-object or absent inbound params normalize to {}; TS outbound request always writes a params object because HarnessClient passes {}; Python omits params when params is None",
                    "errorBehavior": "missing request handler/method yields -32601; handler failure yields -32603; error data is preserved verbatim in client exceptions",
                    "closureBehavior": "input end/close rejects pending and future outbound requests",
                    "batching": "no batch support: each line is classified as one object",
                    "evidence": [
                        ev("packages/sdk/protocol/src/transport.ts", "1-5,57-64,126-166,181-230,232-275", "JsonRpcLineTransport", "framing, classification, malformed-line, error, and closure semantics"),
                        ev("python/sdk/src/deepseek_harness/client.py", "352-432,442-458,469-519", "HarnessClient", "Python outbound ids/params and inbound dispatch behavior"),
                    ],
                },
                "processContract": {
                    "stdoutPolicy": "stdout is reserved for protocol frames; compositions must not load a stdout logger",
                    "readiness": "initialize waits for Loader settlement when a loader service exists",
                    "shutdown": "the shutdown response is flushed before root runtime disposal and process exit 0",
                    "maxTokensAsSuccess": "deployment config default false; when true max-tokens turn/subagent outcomes map to SDK status ok instead of error",
                    "evidence": [
                        ev("packages/sdk/server/src/index.ts", "1-7,42-47,72-100", "sdk-jsonrpc-server apply", "stdout, readiness, shutdown flush/dispose/exit process contract"),
                        ev("packages/sdk/server/src/index.ts", "24-40", "JsonRpcConfig", "maxTokensAsSuccess deployment knob default false"),
                        ev("packages/sdk/server/src/server.ts", "121-132,267-268", "successStatus/subagent.finished", "status mapping"),
                    ],
                },
                "clientToServerMethods": sdk_methods(),
                "serverToClientRequests": reverse,
                "serverToClientNotifications": notifications,
                "sharedTypes": {
                    "SdkPromptContentBlock": {
                        "variants": "ContentBlock merge-extensible union plus inline encoded image",
                        "encodedImageRequired": {"type": "image", "data": "canonical base64 string enforced by attachment admission", "mimeType": "image/png | image/jpeg | image/webp | image/gif"},
                        "encodedImageOptional": {"name": "string display name"},
                        "serverRoutingValidation": "queryContent strictly validates text and encoded image shapes; other merge-extensible blocks pass through to ordinary prompt admission",
                        "evidence": [
                            ev("packages/sdk/protocol/src/types.ts", "80-93", "SdkEncodedImageBlock/SdkPromptContentBlock", "wire image media vocabulary and shape"),
                            ev("packages/sdk/server/src/query-content.ts", "12-52", "queryContent", "server routing validation"),
                            ev("packages/llm/llm/src/types.ts", "68-119,139-157", "ContentBlockMap", "core merge-extensible content block vocabulary"),
                        ],
                    },
                    "CommandExecution": {
                        "required": {"commandId": "non-empty string", "result.kind": "success | error"},
                        "successOptional": {"text": "string", "sourceEventSeq": "non-negative safe integer <= 2^53-1"},
                        "errorRequired": {"text": "non-blank string"},
                        "optionalNullPolicy": "optional success fields must be omitted, not null",
                        "evidence": [
                            ev("packages/sdk/client/src/client.ts", "638-656", "commandExecution", "TypeScript decode rules"),
                            ev("python/sdk/src/deepseek_harness/models.py", "41-78", "CommandExecution/CommandResult", "Python pydantic decode rules"),
                        ],
                    },
                    "SessionEvent": {
                        "envelopeRequired": {"type": "string event discriminator", "seq": "non-negative safe integer", "time": "Unix epoch milliseconds", "data": "variant payload"},
                        "surfaceOnlyFields": "surfaceOp/sourceEventSeqs only on system/message, developer/message, user/message, assistant/message, tool/result",
                        "ignorable": "true means an unknown type may be skipped; absent means required",
                        "sdkProjection": "the SDK streams the full event verbatim and does not reduce it to a stable public schema",
                        "consumedValidation": "TS validates assistant/message content block type tags and turn/end reason envelopes; Python extracts text and reason kind with weaker structural validation",
                        "evidence": [
                            ev("packages/core/session/src/types.ts", "297-446,493-534", "SessionEventMap/SessionEvent", "event envelope and core variants"),
                            ev("packages/sdk/client/src/api.ts", "341-363", "validatedSessionEvent", "TypeScript consumed-field validation"),
                            ev("python/sdk/src/deepseek_harness/api.py", "305-342", "final_response/finish_reason", "Python projection and validation"),
                        ],
                    },
                    "AskUserQuestionItem": {
                        "required": {"id": "string", "question": "string"},
                        "optional": {"detail": "string", "header": "string", "options": "array label plus optional description", "multiSelect": "boolean", "intent": "plan-review or approval object"},
                        "answers": "answer id, selected string labels, optional custom string; server requires exactly one answer per original id",
                        "evidence": [ev("packages/interaction/user-questions/src/types.ts", "9-87", "AskUserQuestion* types", "question/answer type vocabulary")],
                    },
                },
                "typescriptPythonCompatibility": {
                    "sameWireRequirements": [
                        "both clients speak newline-delimited JSON-RPC 2.0 over child stdio",
                        "both use string UUID request ids and accept string or numeric response ids in practice",
                        "both normalize non-object inbound params to an empty object",
                        "both ignore malformed JSON lines",
                        "both correlate session-tree notifications using subagent.started parent/child edges",
                        "both require command completion notifications to match commandId and require command/run + command/done lifecycle evidence",
                    ],
                    "verifiedDivergences": [
                        {"area": "initialize result strictness", "typescript": "requires serverInfo.name/version strings", "python": "pydantic model permits absent/null serverInfo, name, version", "evidence": [ev("packages/sdk/client/src/client.ts", "337-347", "HarnessClient.initialize", "TS strict validation"), ev("python/sdk/src/deepseek_harness/models.py", "32-39", "ServerInfo/InitializeResponse", "Python optional fields")]},
                        {"area": "shutdown params", "typescript": "sends params as {}", "python": "omits params when None", "evidence": [ev("packages/sdk/client/src/client.ts", "414-438,499-509", "request/performClose", "TS outbound params {}"), ev("python/sdk/src/deepseek_harness/client.py", "118-121,371-375", "close/_request_raw", "Python params omission")]},
                        {"area": "environment", "typescript": "a provided env object replaces the parent environment entirely", "python": "provided env entries merge over os.environ", "evidence": [ev("packages/sdk/client/src/types.ts", "38-44", "HarnessClientOptions.env", "TS documented replacement"), ev("python/sdk/src/deepseek_harness/client.py", "88-91", "HarnessClient.start", "Python merge")]} ,
                        {"area": "high-level session creation", "typescript": "harness.session() is a local handle with no wire traffic", "python": "start_session() starts/initializes the runtime before returning a handle", "evidence": [ev("packages/sdk/client/src/api.ts", "100-108", "DeepSeekHarness.session", "TS no-traffic handle"), ev("python/sdk/src/deepseek_harness/api.py", "175-178", "DeepSeekHarness.start_session", "Python starts runtime")]} ,
                        {"area": "assistant final response compatibility", "typescript": "only data.message.content is read", "python": "accepts data.message.content or legacy data.content", "evidence": [ev("packages/sdk/client/src/api.ts", "377-387", "finalResponse", "TS nested message only"), ev("python/sdk/src/deepseek_harness/api.py", "305-322", "final_response", "Python fallback content owner")]} ,
                        {"area": "turn/end validation", "typescript": "validates nested aborted reason kinds including hook reason string", "python": "requires only string data.reason.kind", "evidence": [ev("packages/sdk/client/src/api.ts", "309-334", "validatedTurnEndReason", "TS validation"), ev("python/sdk/src/deepseek_harness/api.py", "325-342", "finish_reason", "Python kind extraction")]},
                        {"area": "default initialization timeout", "typescript": "10000 ms", "python": "30 seconds", "evidence": [ev("packages/sdk/client/src/types.ts", "45-55", "HarnessClientOptions", "TS defaults"), ev("python/sdk/src/deepseek_harness/client.py", "28-43", "HarnessConfig", "Python defaults")]},
                    ],
                },
            },
            "acp": {
                "dependency": {"package": "@agentclientprotocol/sdk", "version": "1.4.0", "protocolVersion": 1, "evidence": [ev("packages/acp/acp/package.json", "34-37", "dependencies", "ACP SDK dependency version"), ev("node_modules/.pnpm/@agentclientprotocol+sdk@1.4.0_zod@4.6.6/node_modules/@agentclientprotocol/sdk/dist/schema/index.js", "1-52", "AGENT_METHODS/CLIENT_METHODS/PROTOCOL_VERSION", "generated protocol constants")]},
                "wire": {
                    "format": "ACP v1 newline-delimited JSON over stdio using the upstream SDK ndJsonStream",
                    "jsonRpcIds": "null, string, or finite number are valid ids in upstream message classification",
                    "batching": "upstream SDK classifies and handles non-empty JSON arrays as batches; unlike the DSH SDK transport this is part of the dependency behavior",
                    "malformedLines": "non-JSON lines receive a protocol -32700 parse error frame; non-object/non-array JSON receives -32600 invalid request",
                    "errorCodes": {"parseError": -32700, "invalidRequest": -32600, "methodNotFound": -32601, "invalidParams": -32602, "internalError": -32603, "requestCancelled": -32800, "authRequired": -32000, "resourceNotFound": -32002},
                    "evidence": [
                        ev("node_modules/.pnpm/@agentclientprotocol+sdk@1.4.0_zod@4.6.6/node_modules/@agentclientprotocol/sdk/dist/stream.js", "13-91", "ndJsonStream", "NDJSON framing and malformed-input errors"),
                        ev("node_modules/.pnpm/@agentclientprotocol+sdk@1.4.0_zod@4.6.6/node_modules/@agentclientprotocol/sdk/dist/jsonrpc.js", "31-75,990-1032", "JSON-RPC guards/RequestError", "id, batch, response, and error-code rules"),
                    ],
                },
                "implementedAgentMethods": [
                    {"method": "initialize", "requestDef": "InitializeRequest", "responseDef": "InitializeResponse", "evidence": [ev("packages/acp/acp/src/index.ts", "179-193,379", "implementation.initialize", "single protocol version and capabilities response")]},
                    {"method": "authenticate", "requestDef": "AuthenticateRequest", "responseDef": "AuthenticateResponse", "evidence": [ev("packages/acp/acp/src/index.ts", "195-197,380-383", "authenticate", "no-op success")]},
                    {"method": "session/new", "requestDef": "NewSessionRequest", "responseDef": "NewSessionResponse", "evidence": [ev("packages/acp/acp/src/index.ts", "199-239,384", "newSession", "fresh random UUID session, validation, config options, durable flush")]},
                    {"method": "session/list", "requestDef": "ListSessionsRequest", "responseDef": "ListSessionsResponse", "evidence": [ev("packages/acp/acp/src/index.ts", "293-331,385", "listSessions", "filtered newest-first keyset paging")]},
                    {"method": "session/resume", "requestDef": "ResumeSessionRequest", "responseDef": "ResumeSessionResponse", "evidence": [ev("packages/acp/acp/src/index.ts", "241-291,386", "resumeSession", "active, subagent, and cwd mismatch rejection")]},
                    {"method": "session/close", "requestDef": "CloseSessionRequest", "responseDef": "CloseSessionResponse", "evidence": [ev("packages/acp/acp/src/index.ts", "347-359,387", "closeSession", "owned session close and removal")]},
                    {"method": "session/set_config_option", "requestDef": "SetSessionConfigOptionRequest", "responseDef": "SetSessionConfigOptionResponse", "evidence": [ev("packages/acp/acp/src/index.ts", "333-345,388", "setSessionConfigOption", "delegates to model control")]},
                    {"method": "session/prompt", "requestDef": "PromptRequest", "responseDef": "PromptResponse", "evidence": [ev("packages/acp/acp/src/index.ts", "361-365,389", "prompt", "delegates to per-session prompt")]},
                    {"method": "session/cancel", "requestDef": "CancelNotification", "responseDef": None, "notification": True, "evidence": [ev("packages/acp/acp/src/index.ts", "367-370,390", "cancel", "cancels active prompt or autonomous work")]},
                ],
                "emittedClientMethods": [
                    {"method": "session/update", "kind": "notification", "evidence": [ev("packages/acp/acp/src/index.ts", "123-132", "notify", "ordered protocol update emission")]},
                    {"method": "session/request_permission", "kind": "request", "evidence": [ev("packages/acp/acp/src/index.ts", "155-176", "approval/request listener", "one-shot machine permission request and mapping")]},
                ],
                "unimplementedSchemaSurface": {
                    "agentMethodsPresentInSdkButNotRegistered": [
                        "logout", "providers/list", "providers/set", "providers/disable", "session/load", "session/set_mode",
                        "session/delete", "session/fork", "mcp/message", "nes/start", "nes/suggest", "nes/accept",
                        "nes/reject", "nes/close",
                    ],
                    "agentNotificationsPresentInSdkButNotRegistered": [
                        "document/didOpen", "document/didChange", "document/didClose", "document/didSave", "document/didFocus",
                    ],
                    "clientMethodsNotUsedByBridge": [
                        "fs/write_text_file", "fs/read_text_file", "terminal/create", "terminal/output", "terminal/release",
                        "terminal/wait_for_exit", "terminal/kill", "mcp/connect", "mcp/message", "mcp/disconnect",
                        "elicitation/create", "elicitation/complete",
                    ],
                    "compatImplication": "these are outside the bridge's observed automation contract; do not infer support from their presence in @agentclientprotocol/sdk 1.4.0 schema. Unregistered requests should exercise upstream method-not-found behavior, while notification behavior belongs to the upstream connection dispatcher.",
                    "evidence": [
                        ev("packages/acp/acp/src/index.ts", "373-390", "ACP app registrations", "complete registered agent method/notification surface"),
                        ev("node_modules/.pnpm/@agentclientprotocol+sdk@1.4.0_zod@4.6.6/node_modules/@agentclientprotocol/sdk/dist/schema/index.js", "1-52", "AGENT_METHODS/CLIENT_METHODS", "complete upstream method vocabulary"),
                    ],
                },
                "initializeContract": {
                    "agentInfo": {"name": "deepseek-harness-acp", "version": "0.0.1"},
                    "authMethods": [],
                    "capabilities": {"mcpCapabilities": {"http": True}, "promptCapabilities": {"image": "dynamic boolean", "audio": False, "embeddedContext": False}, "sessionCapabilities": {"close": {}, "list": {}, "resume": {}}},
                    "imageCapabilityRule": "image true only when attachment service exists, deployment image limits overlap the four raster types, configured provider/model exist, and model info declares image input; all unknowns/failures are false",
                    "evidence": [ev("packages/acp/acp/src/index.ts", "179-193", "initialize", "exact advertised capability shape"), ev("packages/acp/acp/src/content.ts", "89-104", "supportsAcpImagePrompts", "dynamic image capability predicate")],
                },
                "contentPolicy": {
                    "promptBaseline": ["text", "resource_link"],
                    "conditional": {"image": "only when initialize advertised image true"},
                    "rejected": {"audio": "invalid params", "resource": "invalid params", "unknown type": "invalid params"},
                    "image": {"mimeTypes": ["image/png", "image/jpeg", "image/webp", "image/gif"], "data": "canonical RFC4648 base64 only; whitespace and URL-safe aliases rejected", "ordering": "all blocks validate before any image batch write; durable refs reconstruct in wire order"},
                    "resourceLinkProjection": "appends exactly newline + [resource_link name=<json> uri=<json>] + newline to pending text",
                    "emptyPrompt": "rejected unless at least one image or nonblank text exists after reconstruction",
                    "assistantProjection": "nonempty text blocks become agent_message_chunk; reasoning becomes agent_thought_chunk; images are reread, integrity-verified, base64 emitted; unsupported blocks stay off wire",
                    "evidence": [ev("packages/acp/acp/src/content.ts", "10-19,41-79,106-203,206-237", "content admission/projection", "full content policy")],
                },
                "updateProjection": {
                    "assistant/message": ["reasoning -> agent_thought_chunk", "text/image -> agent_message_chunk", "optional usage_update after content when usage, context size, and token meter all exist"],
                    "tool/call": {"sessionUpdate": "tool_call", "kind": "other", "status": "in_progress", "rawInput": "parsed JSON arguments or raw string when malformed"},
                    "tool/result": {"sessionUpdate": "tool_call_update", "status": "failed when message.isError true else completed", "content": "converted text/image blocks wrapped as type content"},
                    "ordering": "per-session outputTail serializes update delivery; prompt resolves only after root, descendants, and queued updates settle",
                    "evidence": [ev("packages/acp/acp/src/updates.ts", "16-45,52-85,87-111", "assistantUpdates/tool updates/usage", "event-to-update transformations"), ev("packages/acp/acp/src/session.ts", "324-371,482-526", "onSessionEvent/settleAfterQuiescence", "ordering and settlement")],
                },
                "stopReasonMapping": {"completed": "end_turn", "max-tokens": "max_tokens", "aborted": "end_turn", "interrupted": "cancelled", "blocked": "end_turn", "error": "internal error response rather than stop reason", "unknownOrMissingTerminal": "cancelled in settlement edge cases", "defaultMergeExtension": "end_turn", "evidence": [ev("packages/acp/acp/src/codec.ts", "14-35", "turnEndToStopReason", "turn-end to ACP stop mapping"), ev("packages/acp/acp/src/session.ts", "507-526", "prompt settlement", "cancel/error terminal behavior")]},
                "mcpPolicy": {
                    "acceptedTransports": ["stdio object without type", "type http"],
                    "rejectedTransports": ["sse", "acp", "any other type"],
                    "stdio": {"command": "absolute path required", "cwd": "session cwd", "args": "wire array verbatim", "env": "ordered name/value entries; nonempty names, no = or NUL in name, no NUL in value, duplicates rejected case-sensitively"},
                    "http": {"url": "absolute http or https URL", "headers": "valid HTTP header names/values, duplicates rejected case-insensitively"},
                    "serverName": "blank/control names invalid; valid names up to 32 chars [A-Za-z0-9_-] pass unchanged; otherwise NFKD slug plus sha256 prefix digest, max 32 chars; duplicate normalized names rejected",
                    "evidence": [ev("packages/acp/acp/src/mcp.ts", "20-73,76-132", "mountAcpMcpServers/entriesToRecord/normalizeServerName/assertHttpUrl", "MCP transport translation and validation")],
                },
                "modelConfig": {
                    "ids": {"model": "model", "reasoning": "reasoning_effort"},
                    "modelValueEncoding": "JSON.stringify([provider, model]) as an opaque string",
                    "providerDefaultReasoningValue": "empty string, offered only when no default effort exists",
                    "mutationRules": "value must be a string; unknown config id/model value/reasoning value invalid; mutations serialize in receive order and apply from next model step",
                    "evidence": [ev("packages/acp/acp/src/model-control.ts", "8-11,61-91,146-177,192-195", "AcpModelControl", "config ids, opaque value encoding, mutation validation")],
                },
                "sessionListAndWorkspace": {
                    "workspace": "cwd must be absolute; additionalDirectories may be omitted, null, or empty, but non-empty arrays reject",
                    "listingFilter": "excludes active/activating sessions, subagent-origin sessions, sessions without absolute cwd, and cwd mismatches",
                    "ordering": "newest first by createdAt descending, then sessionId ascending by raw UTF-8 bytes",
                    "cursor": "canonical unpadded base64url of compact JSON [createdAt, sessionId], two fields exactly, non-negative safe integer createdAt, non-empty sessionId; regex [A-Za-z0-9_-]+ and canonical re-encoding required",
                    "defaultPageSize": 100,
                    "evidence": [ev("packages/acp/acp/src/index.ts", "57,293-331,467-518", "listSessions/cursor/workspace validation", "list filtering and opaque cursor contract")],
                },
                "promptLifecycle": {
                    "singleFlight": "one prompt per ACP session; concurrent prompt is invalid params",
                    "settlement": "waits for root idle, descendant work quiescence, and serialized output drain; explicit cancellation returns stopReason cancelled even if underlying cancellation has no terminal event",
                    "error": "assistant output conversion failure or unsuperseded agent/turn error becomes JSON-RPC internal error",
                    "evidence": [ev("packages/acp/acp/src/session.ts", "223-310,482-536", "AcpSession.prompt/settleAfterQuiescence", "single-flight admission and settlement")],
                },
                "schemaExtracts": schema_extracts,
            },
        },
        "inference": [
            {"statement": "Rust should expose a compatibility facsimile of the DSH SDK framing before attempting idiomatic batching or extensions; adding batch support to dsh-sdk would be an observable extension, not required parity.", "basis": "DSH transport handles one object per line and ignores malformed lines, while ACP upstream explicitly supports batch arrays.", "confidence": "high"},
            {"statement": "session.event should remain a pass-through JSON value in initial Rust SDK parity rather than a closed Rust enum, because SessionEventMap and ContentBlockMap are merge-extensible in TypeScript.", "basis": "merge-extensible type maps and the SDK contract's full-envelope forwarding", "confidence": "high"},
            {"statement": "ACP schema extracts are necessary but insufficient: the bridge intentionally rejects valid schema inputs such as non-empty additionalDirectories, audio, embedded resources, SSE/ACP MCP transports, noncanonical base64, and concurrent prompts.", "basis": "adapter-level validation in TypeScript source", "confidence": "high"},
            {"statement": "A permissive compatibility reader may need Python's legacy assistant content fallback, but a strict wire emitter should always emit data.message.content.", "basis": "Python accepts both shapes while TypeScript only reads nested message content", "confidence": "medium"},
        ],
    }
    (OUT / "compatibility-inventory.json").write_text(json.dumps(inventory, indent=2, sort_keys=True) + "\n")
    (OUT / "fixtures.json").write_text(json.dumps(fixture_catalog(), indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    main()
