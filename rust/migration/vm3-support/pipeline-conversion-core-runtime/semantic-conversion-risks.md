# Semantic conversion risks — core-runtime

Baseline `4e26708c6bbcd74823115e1e50aa333a6556a00e`; lane `core-runtime`; command `python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane core-runtime --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-core-runtime`.
Counts are line-level lexical risk sites over the 489 extracted TypeScript/JavaScript inputs, not claims that every line is a defect. Examples cite exact oracle paths and lines.

| Risk | Severity | Files | Line sites | Conversion consequence |
|---|---:|---:|---:|---|
| `serde_shape_and_discriminants` | critical | 399 | 8225 | Literal unions, null-vs-absent, readonly objects and discriminated shapes require exact serde enums/tagged representations. |
| `persistence_formats_and_migrations` | critical | 89 | 497 | Session format, JSONL/SQLite schema and migration bytes are durable compatibility contracts. |
| `async_streams_generators_cancellation` | critical | 105 | 465 | Promises, async iteration, AbortSignal/cancellation and streaming must map to explicit Rust futures/streams/cancellation tokens. |
| `event_maps_and_declaration_merging` | critical | 126 | 290 | Declaration merging extends event/service maps across packages; a flat skeletal type translation cannot preserve merge semantics. |
| `plugin_registration_effects` | critical | 93 | 280 | Cordis ctx.effect/on registrations are semantic effects and cleanup edges, not ordinary function calls. |
| `process_wire_and_resource_boundaries` | critical | 116 | 275 | Process spawning, workers, network, JSON-RPC, node builtins and IPC need explicit runtime/process-boundary equivalents. |
| `branded_or_opaque_types` | critical | 83 | 201 | Branded/opaque identities must become newtypes or validated phantom types; plain String/f64 erases cross-boundary confusion protection. |
| `error_typing_and_control_flow` | high | 273 | 2634 | TypeScript exception behavior and HarnessError coding need typed Rust error enums/Result boundaries. |
| `class_lifecycle_disposal` | high | 182 | 336 | Classes hide ownership, mutable state, disposal ordering and framework lifecycle; constructors/dispose methods are not rendered. |
| `localization_and_copy` | medium | 20 | 47 | Connector presentation/locales contain user-visible copy and locale selection that must not be hardcoded or dropped. |
| `jsx_render_and_assets` | medium | 8 | 14 | JSX structure, CSS module and assets require GPUI layout/style translation; CSS asset assignment is currently omitted. |

## `async_streams_generators_cancellation` — critical

Promises, async iteration, AbortSignal/cancellation and streaming must map to explicit Rust futures/streams/cancellation tokens.

- `packages/core/agent-loop/src/agent.ts:56` — `abort: AbortController`
- `packages/core/agent-loop/src/agent.ts:60` — `| { kind: 'running'; abort: AbortController; turn: number; step: number; wakeRequested: boolean }`
- `packages/core/agent-loop/src/agent.ts:93` — `function abortedCancelCause(signal: AbortSignal): AgentCancelCause | undefined {`
- `packages/core/agent-loop/src/agent.ts:142` — `private readonly lifetimeSignal: AbortSignal,`
- `packages/core/agent-loop/src/agent.ts:201` — `runMaintenance<T>(job: (signal: AbortSignal) => Promise<T>): Promise<T> {`

## `branded_or_opaque_types` — critical

Branded/opaque identities must become newtypes or validated phantom types; plain String/f64 erases cross-boundary confusion protection.

- `packages/core/agent-default-model/src/index.ts:13` — `import { brandString } from '@deepseek-ai/dsh-brand'`
- `packages/core/agent-default-model/src/index.ts:41` — `: { reasoningEffort: brandString<ReasoningEffortId>(settings.reasoningEffort) },`
- `packages/core/agent-loop/src/assistant-stream.ts:3` — `import { brandString } from '@deepseek-ai/dsh-brand'`
- `packages/core/agent-loop/src/assistant-stream.ts:46` — `this.attemptId = brandString<LlmAttemptId>(`${sessionId}:${attempt}`)`
- `packages/core/agent-loop/src/index.ts:12` — `import { brandString } from '@deepseek-ai/dsh-brand'`

## `class_lifecycle_disposal` — high

Classes hide ownership, mutable state, disposal ordering and framework lifecycle; constructors/dispose methods are not rendered.

- `packages/core/agent-default-model/src/index.ts:49` — `export class AgentDefaultModelConfig extends Service {`
- `packages/core/agent-loop/src/agent.ts:111` — `export class ReactLoopAgent implements Agent {`
- `packages/core/agent-loop/src/agent.ts:312` — `toolSet.dispose()`
- `packages/core/agent-loop/src/agent.ts:317` — `toolSet.dispose()`
- `packages/core/agent-loop/src/agent.ts:388` — `decision.toolSet.dispose()`

## `error_typing_and_control_flow` — high

TypeScript exception behavior and HarnessError coding need typed Rust error enums/Result boundaries.

- `packages/core/agent-default-model/src/index.ts:93` — `this.saves = saved.catch(() => {})`
- `packages/core/agent-loop/src/agent.ts:30` — `import { assertNever, deepFreeze } from '@deepseek-ai/dsh-util-values'`
- `packages/core/agent-loop/src/agent.ts:106` — `return assertNever(cause)`
- `packages/core/agent-loop/src/agent.ts:202` — `if (this.phase.kind !== 'idle') throw new Error(`agent "${this.id}" already has active work`)`
- `packages/core/agent-loop/src/agent.ts:274` — `} catch (_error) {`

## `event_maps_and_declaration_merging` — critical

Declaration merging extends event/service maps across packages; a flat skeletal type translation cannot preserve merge semantics.

- `packages/core/agent-default-model/src/index.ts:17` — `declare module '@deepseek-ai/cordis' {`
- `packages/core/agent-loop/src/agent.ts:164` — `this.dispatch.emit('agent/status', { status })`
- `packages/core/agent-loop/src/agent.ts:267` — `this.dispatch.emit('agent/error', { turn, step, error })`
- `packages/core/agent-loop/src/agent.ts:476` — `(frame) => { this.dispatch.emit('agent/assistant-stream', { frame }) },`
- `packages/core/agent-loop/src/assistant-stream.ts:16` — `import type { SessionEventMap, SessionId, SessionSeq } from '@deepseek-ai/dsh-session'`

## `jsx_render_and_assets` — medium

JSX structure, CSS module and assets require GPUI layout/style translation; CSS asset assignment is currently omitted.

- `packages/session-query/session-log-export/src/client/CopyToast.tsx:29` — `? <Toast key={notice.seq} text={t('toast.copied')} tone="success" onDone={dismiss} />`
- `packages/session-query/session-log-export/src/client/Dialog.tsx:45` — `return (<Modal ... footer={<Button .../>} />)`
- `packages/session/message-quotes/src/client/QuoteSelection.tsx:19` — `return <button type="button" className={css.action} aria-label={t('quote.add')}`
- `packages/session/message-quotes/src/client/QuotedUserText.tsx:9` — `return <QuotePreview text={node.data.text} />`
- `packages/session/message-quotes/src/client/QuoteSelection.module.css:1` — `.action { padding: 5px 10px; border-radius: 999px; ... }`

## `localization_and_copy` — medium

Connector presentation/locales contain user-visible copy and locale selection that must not be hardcoded or dropped.

- `packages/core/system-prompt/src/index.ts:300` — `/** Code-unit name comparison — locale-independent, so the order is identical on every machine. */`
- `packages/core/tools/src/contracts.ts:379` — `| { kind: 'ask'; reason?: string; displayReason?: { readonly en: string; readonly [locale: string]: string } }`
- `packages/session-query/session-log-export/src/client/CopyToast.tsx:7` — `import { NS } from './locales.ts'`
- `packages/session-query/session-log-export/src/client/CopyToast.tsx:31` — `? <Toast key={notice.seq} text={t('toast.copied')} tone="success" onDone={dismiss} />`
- `packages/session-query/session-log-export/src/client/CopyToast.tsx:35` — `text={t(notice.kind === 'preparationFailed' ? 'toast.preparationFailed' : 'toast.clipboardFailed')}`

## `persistence_formats_and_migrations` — critical

Session format, JSONL/SQLite schema and migration bytes are durable compatibility contracts.

- `packages/core/agent-loop/src/index.ts:713` — `// oxlint-disable-next-line typescript/no-deprecated -- Existing Session history read; migration deferred.`
- `packages/core/agent-loop/src/runtime-context.ts:32` — `// oxlint-disable-next-line typescript/no-deprecated -- Existing Session history read; migration deferred.`
- `packages/core/session/src/index.ts:227` — `* of the log. A Session format migration retains records on a best-effort`
- `packages/core/session/src/index.ts:319` — `* synthesized (stamped with the current {@link SESSION_FORMAT_VERSION}) so`
- `packages/core/session/src/index.ts:1154` — `// oxlint-disable-next-line typescript/no-deprecated -- Existing fork snapshot read; migration deferred.`

## `plugin_registration_effects` — critical

Cordis ctx.effect/on registrations are semantic effects and cleanup edges, not ordinary function calls.

- `packages/core/agent-loop/src/agent.ts:360` — `const stopRecovery = this.ctx.on('session/event', (session, event) => {`
- `packages/core/agent-loop/src/index.ts:332` — `ctx.effect(() => () => ownership.dispose(), 'agentLoop.transactions()')`
- `packages/core/agent-loop/src/index.ts:333` — `this.modelProjectionHandle = await ctx.sessionProjections.register(modelSelectionProjectionDefinition)`
- `packages/core/agent-loop/src/index.ts:334` — `this.inboxProjectionHandle = await ctx.sessionProjections.register(inboxProjectionDefinition)`
- `packages/core/agent-loop/src/index.ts:335` — `ctx.effect(() => ctx.agents.setFactory(this), 'agentLoop.setFactory()')`

## `process_wire_and_resource_boundaries` — critical

Process spawning, workers, network, JSON-RPC, node builtins and IPC need explicit runtime/process-boundary equivalents.

- `packages/core/agent-loop/src/index.ts:10` — `import { randomUUID } from 'node:crypto'`
- `packages/core/agent/src/index.ts:10` — `import { AsyncLocalStorage } from 'node:async_hooks'`
- `packages/core/agent/src/index.ts:11` — `import { isPromise } from 'node:util/types'`
- `packages/core/session/src/surface.ts:6` — `* of `node:` imports (they break the vite bundle).`
- `packages/core/session/src/surface.ts:448` — `* `node:util`'s isDeepStrictEqual to keep this module browser-safe.`

## `serde_shape_and_discriminants` — critical

Literal unions, null-vs-absent, readonly objects and discriminated shapes require exact serde enums/tagged representations.

- `packages/core/agent-default-model/src/index.ts:31` — `reasoningEffort: Volatile<string | undefined>`
- `packages/core/agent-default-model/src/index.ts:35` — `function selection(settings: { provider: string; model: string; reasoningEffort?: string }): ModelSelection {`
- `packages/core/agent-default-model/src/index.ts:39` — `...settings.reasoningEffort === undefined`
- `packages/core/agent-default-model/src/index.ts:58` — `constructor(private readonly ownerContext: Context, private config: Config) {`
- `packages/core/agent-default-model/src/index.ts:72` — `...reasoningEffort === undefined ? {} : { reasoningEffort },`

## Type-system conversion pressure

Annotation sites inspected: **11867**. Feature-bearing unique annotation sites: **4282**. Missing/inferred annotations represented as broad fallback: **265**.

The table below counts feature occurrences; one annotation can carry multiple features.

| Type feature | Occurrences |
|---|---:|
| `nominal_or_primitive` | 7585 |
| `union` | 1040 |
| `promise` | 920 |
| `number_precision` | 864 |
| `literal_type` | 425 |
| `top_type` | 347 |
| `utility_generic` | 336 |
| `inline_object` | 333 |
| `indexed_or_tuple` | 283 |
| `function_type` | 268 |
| `missing` | 265 |
| `type_operator` | 85 |
| `intersection` | 78 |
| `runtime_builtin_representation` | 74 |
| `type_predicate_or_assertion` | 59 |
| `never_type` | 27 |
| `branded_or_opaque` | 26 |
| `stream_or_generator` | 25 |
| `conditional_type` | 23 |
| `mapped_type` | 11 |
| `primitive_without_direct_serde` | 9 |

Representative generated-type erosion (small snippets only):

- `packages/compaction/compaction-basic/src/summarizer.ts:22`; generated type line 96: `pub type SummaryRoute = Pick;` — utility_or_assertion_type_as_nominal
- `packages/compaction/compaction-basic/src/summarizer.ts:90`; generated type line 108: `pub type SummaryResult = serde_json::Value;` — erased_to_json_value
- `packages/compaction/compaction-basic/src/types.ts:81`; generated type line 185: `pub type ResolvedCompactSpec = Omit;` — utility_or_assertion_type_as_nominal
- `packages/connector/cli-account/src/runtime.ts:13`; generated type line 392: `pub type CliAccountRuntimeOptions = Pick;` — utility_or_assertion_type_as_nominal
- `packages/connector/dingtalk/src/account.ts:47`; generated type line 455: `pub type Release = Pick;` — utility_or_assertion_type_as_nominal
- `packages/connector/linear/src/locales.ts:5`; generated type line 676: `pub type ShippedText = Readonly;` — utility_or_assertion_type_as_nominal
- `packages/connector/notion/src/locales.ts:5`; generated type line 689: `pub type ShippedText = Readonly;` — utility_or_assertion_type_as_nominal
- `packages/connector/tencent-docs/src/locales.ts:5`; generated type line 702: `pub type ShippedText = Readonly;` — utility_or_assertion_type_as_nominal
