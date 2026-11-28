# Semantic conversion risk register — ui-conversation-tools
Scope: conversion risks that remain even when extraction succeeds. Evidence paths refer to the TypeScript oracle unless explicitly marked generated.
## R1 — critical: Branded/opaque identity erasure
13 branded type aliases render as bare `Branded` or otherwise lose their tag/generic argument.

Evidence:
- `packages/browser-use/browser-use/src/brand.ts:6` — `export type BrowserUseProviderName = Branded<'BrowserUseProviderName'>`
- `packages/client/ui-conversation/src/client/contract/groups.ts:7` — `export type NodeKey = Branded<'ConversationNodeKey'>`
- `packages/mcp/mcp-client/src/types.ts:115` — `export type McpOAuthAttemptId = Branded<'McpOAuthAttemptId'>`

Required conversion control: Use newtype wrappers or validated string types preserving construction constraints; do not use unparameterized aliases.

## R2 — critical: Serde shape versus callback/runtime object confusion
751 interfaces are uniformly given serde derives, but 122 interfaces contain runtime-only function, AbortSignal, ReactNode, Promise, or Uint8Array properties; 202 interface properties are function-typed.

Evidence:
- `packages/client/ui-approval/src/client/contract/slots.ts:223` — `canAnswer: () => boolean`
- `packages/client/ui-approval/src/client/contract/slots.ts:225` — `onAllow: () => Promise<void>`

Required conversion control: Split wire/DTO types from runtime props/services. Derive serde only for serialized shapes and model callbacks as traits/closures or GPUI entities.

## R3 — critical: Class lifecycle, private fields, cancellation, and disposal omitted
182 classes and 1378 method-like class members produce no skeleton. PendingApproval uses private fields, Promise.withResolvers, AbortSignal listeners, settlement state, and delegation symbols.

Evidence:
- `packages/client/ui-approval/src/client/contract/slots.ts:84` — `export class PendingApproval`
- `packages/client/ui-approval/src/client/contract/slots.ts:119` — `const completion = Promise.withResolvers<ApprovalDecision>()`
- `packages/client/ui-approval/src/client/contract/slots.ts:132` — `request.signal.addEventListener('abort', onAbort, { once: true })`

Required conversion control: Create explicit lifecycle state machines with Drop/dispose ownership and cancellation tests; never infer them from methods in isolation.

## R4 — critical: Plugin registration effects and module augmentation semantics
146 textual ctx.effect/ctx.on or slot registration matches occur in 47 files; 78 declare-module blocks encode service/context/event/slot/locale augmentation but are raw strings in IR.

Evidence:
- `packages/client/ui-chat/src/client/apply.ts:158` — `ctx.effect(() => ctx.locale.register(NS, { zh, en, ja, es, fr, de, ru, pt }), 'ui-chat: dictionaries')`
- `packages/client/ui-approval/src/client/contract/slots.ts:22` — `declare module '@deepseek-ai/dsh-client-ui-session/client' {`

Required conversion control: Treat registration and merge maps as architecture-level conversion units, not function bodies; verify disposal/HMR behavior explicitly.

## R5 — critical: Async streams/generators and process boundaries
8 files contain AsyncIterable/AsyncGenerator/for-await patterns; the generated async stream example returns unresolved `AsyncIterable` and loses optional parameters. 88 files match process/wire-boundary terms.

Evidence:
- `packages/fs/fs-local/src/fsio.ts:496` — `export async function* streamWholeText(target: LocalTarget, signal?: AbortSignal): AsyncIterable<string> {`
- `packages/subprocess/subprocess-local/src/spawn.ts:11` — `import { type ChildProcess, type SpawnOptions, spawn, spawnSync } from 'node:child_process'`
- `packages/lsp/lsp-stdio/src/connection.ts:2` — `A JSON-RPC endpoint over one language server spawned through the subprocess`

Required conversion control: Map generators to explicit Rust streams with cancellation/backpressure and encode subprocess protocol ownership/timeouts separately.

## R6 — high: Typed error conversion
171 assigned files match HarnessError/class Error/throw-new-error patterns (847 matches). Error coding, causes, and remediation metadata are not represented by signature-only skeletons.

Evidence:
- `packages/fs/fs-local/src/fsio.ts:506` — `throw new FsError(`cannot read "${target.displayPath}": binary file`, 'FS_NOT_TEXT')`
- `packages/fs/fs-local/src/fsio.ts:519` — `if (isAbortError(error)) throw new FsError('read aborted', 'FS_ABORTED')`

Required conversion control: Define per-domain Rust error enums and exact wire/display mappings; fixture-test code, cause, and remediation preservation.

## R7 — high: Persistence/JSON wire formats
49 files match persistence/JSON scan terms. JSON.parse/stringify and protocol constants need exact compatibility, while serde derives in skeletons are speculative.

Evidence:
- `packages/subprocess/subprocess-local/src/runner-protocol.ts:114` — `writeFileSync(files.requestPath, JSON.stringify(request), { flag: 'wx', mode: 0o600 })`
- `packages/subprocess/subprocess-local/src/runner-protocol.ts:174` — `const value: unknown = JSON.parse(readFileSync(path, 'utf8'))`

Required conversion control: Pin schema/version compatibility and unknown-field behavior with byte-level fixtures before implementation.

## R8 — high: JSX/render behavior, nested expressions, and identity
76 TSX files produce 230 outer JSX roots, but jsxmap is JSON text, not GPUI semantics. Conditional branches inside JSX expressions remain expression strings, keys/remounting and hooks are not interpreted.

Evidence:
- `packages/client/ui-chat/src/client/chat/ChatView.tsx:252` — `{openState === 'loading' && <div className={css.hint}>{t('chat.loadingHistory')}</div>}`
- `packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx:58` — `export const AssistantMarkdown = memo(function AssistantMarkdown({`

Required conversion control: Use jsxmap as a checklist only; manually reconstruct GPUI state/entity identity, conditional render trees, keys, focus, and event handlers with UI tests.

## R9 — high: Localization and assets/CSS exclusion
64 files match localization patterns; 38 assigned CSS modules are excluded from the bundle and 51 TS/TSX files import CSS. Exact visual/class contracts therefore leave the deterministic corpus.

Evidence:
- `packages/client/ui-chat/src/client/chat/ChatView.tsx:25` — `import css from './ChatView.module.css'`
- `packages/client/ui-chat/src/client/apply.ts:158` — `ctx.effect(() => ctx.locale.register(NS, { zh, en, ja, es, fr, de, ru, pt }), 'ui-chat: dictionaries')`

Required conversion control: Bundle CSS/assets/locale dictionaries as first-class oracle artifacts and verify sentence-case copy, locale keys, and class-token ownership.

## R10 — high: Wire and protocol compatibility across MCP/LSP/SSH/subprocess
MCP transport selection, LSP JSON-RPC, SSH helper protocol, and subprocess runner files cross process boundaries where signatures alone cannot capture framing, shutdown, or security invariants.

Evidence:
- `packages/mcp/mcp-client/src/transport.ts:10` — `import { StdioClientTransport } from '@modelcontextprotocol/client/stdio'`
- `packages/ssh/ssh/src/helper.ts:190` — `for await (const chunk of stream) {`
- `packages/subprocess/subprocess-local/src/runner-protocol.ts:143` — `const value: unknown = JSON.parse(text)`

Required conversion control: Create protocol transcript fixtures and hostile-input tests at process/wire boundaries; do not rely on serde shape inference.

## Aggregate scan counts

- `async_streams_generators`: 8 files, 12 pattern matches.
- `branded_types`: 10 files, 14 pattern matches.
- `event_or_module_maps`: 69 files, 124 pattern matches.
- `lifecycle_disposal`: 58 files, 130 pattern matches.
- `localization`: 64 files, 362 pattern matches.
- `persistence_or_json`: 49 files, 98 pattern matches.
- `plugin_registration_effects`: 47 files, 146 pattern matches.
- `process_wire_boundaries`: 88 files, 366 pattern matches.
- `typed_errors`: 171 files, 847 pattern matches.
