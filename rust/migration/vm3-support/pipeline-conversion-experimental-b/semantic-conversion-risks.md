# Semantic conversion risks — experimental-b

This register is generated from exact source scans of the 509 extracted lane files. Counts are pattern-based evidence counts, not proof that every occurrence is hard; the cited examples are representative and reproducible.

| Risk | Severity | Files | Matches | Conversion consequence |
|---|---:|---:|---:|---|
| `branded_or_opaque_types` | high | 21 | 53 | Opaque branded ids must become newtypes or validation-aware wrappers, not raw String/f64 or erased Branded aliases. |
| `zod_runtime_schemas` | critical | 40 | 267 | zod schemas carry runtime validation and inference; serde derives alone do not reproduce refinements, defaults, discriminated unions, or error behavior. |
| `async_streams_generators` | critical | 29 | 69 | Async iterables/generators encode stream cardinality, cancellation, backpressure and disposal; Rust async fn signatures are insufficient. |
| `class_lifecycle_disposal` | critical | 64 | 225 | ctx.effect/ctx.on disposal order, AbortController lifetime, reference release and close/dispose methods determine correctness under reload/shutdown. |
| `plugin_registration_effects` | high | 51 | 181 | Cordis plugin registration is effectful and ordering/disposal-sensitive; extracting functions as pure Rust fns loses the runtime composition contract. |
| `error_typing` | high | 201 | 1092 | HarnessError codes, typed expected failures, throws and catch unknown require a Rust error taxonomy rather than serde_json::Value or anyhow-only conversion. |
| `event_maps_module_augmentation` | high | 40 | 52 | Declaration merging/event maps are cross-package typed contracts; Rust needs explicit event enums/registries and merge provenance. |
| `persistence_formats` | critical | 17 | 57 | Session/export/schema versions are durable wire formats; field renames, optionality and version gates must be exact. |
| `localization_assets` | high | 58 | 720 | React copy, locale dictionaries, CSS modules and assets are user-visible behavior; GPUI conversion must carry exact keys, plural/select behavior, styles and asset bytes. |
| `process_wire_boundaries` | critical | 52 | 167 | Workers, child processes, WebSocket/CDP, postMessage and JSON/RPC framing are trust and serialization boundaries that cannot be inferred from type-only skeletons. |

## branded_or_opaque_types — high

Opaque branded ids must become newtypes or validation-aware wrappers, not raw String/f64 or erased Branded aliases.

Evidence:
- `packages/experimental/client-ui-forge/src/types.ts:461` — `export type ForgeLensId = Branded<'ForgeLensId'>`
- `packages/experimental/forge/src/types.ts:26` — `export type ChangeRequestKey = Branded<'ChangeRequestKey'>`
- `packages/experimental/browser-use-stagehand-native/src/index.ts:8` — `import { brandString } from '@deepseek-ai/dsh-brand'`
- `packages/experimental/browser-use-stagehand-native/src/index.ts:100` — `yield ctx.browserUse.register(brandString<BrowserUseProviderName>('stagehand-native'))`
- `packages/experimental/claude-code-mods/src/host-ops.ts:17` — `import { brandString } from '@deepseek-ai/dsh-brand'`

## zod_runtime_schemas — critical

zod schemas carry runtime validation and inference; serde derives alone do not reproduce refinements, defaults, discriminated unions, or error behavior.

Evidence:
- `packages/experimental/browser-use-stagehand-native/src/worker-rpc.ts:9` — `z.object({ ok: z.literal(true), value: z.unknown() }).strict(),`
- `packages/experimental/browser-use-stagehand-native/src/worker-rpc.ts:8` — `const responseSchema = z.discriminatedUnion('ok', [`
- `packages/experimental/browser-use-stagehand-native/src/native.ts:22` — `export const stagehandModelSchema = z.object({`
- `packages/experimental/browser-use-stagehand-native/src/native.ts:58` — `navigate: z.object({ ...pageArgs, url: z.url() }).strict(),`
- `packages/experimental/browser-use-stagehand-native/src/worker-rpc.ts:9` — `z.object({ ok: z.literal(true), value: z.unknown() }).strict(),`

## async_streams_generators — critical

Async iterables/generators encode stream cardinality, cancellation, backpressure and disposal; Rust async fn signatures are insufficient.

Evidence:
- `packages/experimental/client-ui-forge/src/client/mount.ts:125` — `async function* frames(): AsyncGenerator<ForgePanelState> {`
- `packages/test-support/llm-replay/src/index.ts:956` — `async function* replayEntry(entry: ReplayEntry, signal: AbortSignal | undefined, paceMs: number): AsyncIterable<StreamChunk> {`
- `packages/experimental/auto-review/src/index.ts:643` — `async function readDecision(stream: AsyncIterable<StreamChunk>): Promise<AutoReviewDecision> {`
- `packages/experimental/auto-review/src/index.ts:646` — `for await (const chunk of stream) {`
- `packages/experimental/browser-use-stagehand-native/src/index.ts:99` — `ctx.effect(function* () {`

## class_lifecycle_disposal — critical

ctx.effect/ctx.on disposal order, AbortController lifetime, reference release and close/dispose methods determine correctness under reload/shutdown.

Evidence:
- `packages/experimental/client-ui-forge/src/client/mount.ts:144` — `return Object.assign(frames(), { dispose: () => { inner?.dispose() } })`
- `packages/experimental/browser-use-stagehand-native/src/index.ts:156` — `yield () => resources.dispose()`
- `packages/experimental/auto-review/src/index.ts:738` — `const lifecycle = new AbortController()`
- `packages/experimental/auto-review/src/index.ts:740` — `ctx.effect(function* () {`
- `packages/experimental/browser-use-stagehand-native/src/index.ts:99` — `ctx.effect(function* () {`

## plugin_registration_effects — high

Cordis plugin registration is effectful and ordering/disposal-sensitive; extracting functions as pure Rust fns loses the runtime composition contract.

Evidence:
- `packages/experimental/auto-review/src/index.ts:732` — `export function apply(ctx: Context): void {`
- `packages/experimental/auto-review/src/index.ts:740` — `ctx.effect(function* () {`
- `packages/experimental/auto-review/src/index.ts:732` — `export function apply(ctx: Context): void {`
- `packages/experimental/auto-review/src/index.ts:740` — `ctx.effect(function* () {`
- `packages/experimental/browser-use-stagehand-native/src/index.ts:85` — `export function apply(ctx: Context, input: Config): void {`

## error_typing — high

HarnessError codes, typed expected failures, throws and catch unknown require a Rust error taxonomy rather than serde_json::Value or anyhow-only conversion.

Evidence:
- `packages/experimental/browser-use-stagehand-native/src/error.ts:36` — `export class StagehandError extends HarnessError {`
- `packages/experimental/auto-review/src/index.ts:159` — `if (rendered === undefined) throw new Error('auto-review: a required value is not JSON-serializable')`
- `packages/experimental/auto-review/src/index.ts:159` — `if (rendered === undefined) throw new Error('auto-review: a required value is not JSON-serializable')`
- `packages/experimental/auto-review/src/index.ts:190` — `throw new Error(`auto-review: the pending ${mode} tool schema is incomplete`)`
- `packages/experimental/browser-use-stagehand-native/src/error.ts:3` — `import { HarnessError } from '@deepseek-ai/dsh-error'`

## event_maps_module_augmentation — high

Declaration merging/event maps are cross-package typed contracts; Rust needs explicit event enums/registries and merge provenance.

Evidence:
- `packages/experimental/hook-protocol/src/types.ts:9` — `interface SessionEventMap {`
- `packages/experimental/webhook/src/types.ts:8` — `export interface WebhookEventMap {}`
- `packages/experimental/auto-review/src/index.ts:11` — `declare module '@deepseek-ai/dsh-llm/types' {`
- `packages/experimental/client-ui-claude-code-mods/src/client/mount.ts:16` — `declare module '@deepseek-ai/dsh-client-ui-slots' {`
- `packages/experimental/client-ui-claude-code-mods/src/css-modules.d.ts:2` — `declare module '*.module.css' {`

## persistence_formats — critical

Session/export/schema versions are durable wire formats; field renames, optionality and version gates must be exact.

Evidence:
- `packages/experimental/deepseek-chat-import/src/importer.ts:15` — `import { SESSION_FORMAT_VERSION, validateSessionLog } from '@deepseek-ai/dsh-session'`
- `packages/experimental/deepseek-chat-import/src/format.ts:12` — `export const SUPPORTED_EXPORT_FORMAT_VERSION = 3`
- `packages/experimental/claude-code-mods/src/elements.ts:4` — `* tree: validate it, serialize it with callbacks replaced by action ids, and`
- `packages/experimental/claude-code-mods/src/elements.ts:59` — `/** What a serialized tree may carry per prop: scalars only. */`
- `packages/experimental/claude-code-mods/src/host-ops.ts:219` — `function serializeStore(plugin: string, write: () => Promise<void>): Promise<void> {`

## localization_assets — high

React copy, locale dictionaries, CSS modules and assets are user-visible behavior; GPUI conversion must carry exact keys, plural/select behavior, styles and asset bytes.

Evidence:
- `{"missingCssAssignments": ["packages/experimental/client-ui-claude-code-mods/src/client/Band.module.css", "packages/experimental/client-ui-forge/src/client/ChangesTab.module.css", "packages/experimental/client-ui-forge/s`
- `packages/experimental/client-ui-claude-code-mods/src/client/Band.tsx:5` — `import css from './Band.module.css'`
- `packages/experimental/auto-review/src/index.ts:42` — `import { deniedDisplayReason } from './locales.ts'`
- `packages/experimental/client-ui-claude-code-mods/src/client/Band.tsx:4` — `import { NS } from './locales.ts'`
- `packages/experimental/client-ui-claude-code-mods/src/client/Band.tsx:5` — `import css from './Band.module.css'`

## process_wire_boundaries — critical

Workers, child processes, WebSocket/CDP, postMessage and JSON/RPC framing are trust and serialization boundaries that cannot be inferred from type-only skeletons.

Evidence:
- `packages/experimental/browser-use-stagehand-native/src/worker-client.ts:26` — `worker = new Worker(entry, { workerData: config, execArgv: [], env })`
- `packages/experimental/inspector/src/host/bridge/controller.ts:5` — `import { MessageChannel, Worker, type MessagePort, type WorkerOptions } from 'node:worker_threads'`
- `packages/experimental/browser-use-stagehand-native/src/index.ts:37` — `/** CDP HTTP or WebSocket endpoint, required only for attach mode. */`
- `packages/experimental/browser-use-stagehand-native/src/worker-client.ts:3` — `import { Worker } from 'node:worker_threads'`
- `packages/experimental/browser-use-stagehand-native/src/worker-client.ts:26` — `worker = new Worker(entry, { workerData: config, execArgv: [], env })`

## Cross-cutting interpretation

- The IR preserves full top-level statement text, so many bodies are not irretrievably lost. The risk is that the generated Rust skeletons do not surface the semantics as conversion units, which makes manual re-reading unavoidable.
- Zod validation, branded types, durable formats and process/worker wire boundaries require explicit Rust design and oracle tests before implementation migration.
- UI conversion requires locale dictionaries, CSS modules and asset files in addition to JSX structure; the current bundle excludes all eight assigned CSS modules.
