# Compaction and token-accounting audit

Lane: `compaction-token-accounting-audit`. This directory is validation material only. I made no production-code, manifest, lockfile, test, or migration ownership edits, ran no git mutation, and ran no Rust build or broad compile.

## Artifacts

- `audit-findings.json` — machine-readable oracle contract, target state, and prioritized risks with exact citations.
- `validation-fixtures.json` — oracle-derived fixtures F01-F16 for future Rust implementation validation.
- `validate_static.py` — dependency-free static scanner and arithmetic checker; performs no compilation.
- `static-validation-report.json` — report generated against `/Users/devin/repos/deepseek-harness-gpui` on this VM.

Run the scanner against the inspected read-only checkout:

```sh
python3 validate_static.py \
  --target /Users/devin/repos/deepseek-harness-gpui \
  --fixtures validation-fixtures.json
```

The current report has `target_readiness: blocked`, 30 `ok` checks, 22 `gap` checks, and 0 arithmetic `fail` checks. `gap` means required production behavior is absent or still a generated placeholder. The script exits nonzero only for inconsistent fixture arithmetic or scan errors; use the JSON `target_readiness` field for migration readiness.

## Verified target state

Verified facts, not inference:

1. Every directly relevant migration unit is still the generated three-line placeholder: compaction service `rust/crates/compaction/compaction/src/units/u027a/mod.rs:1-3`, basic compaction `rust/crates/compaction/compaction-basic/src/units/u032a/mod.rs:1-3`, tool-result pruner `rust/crates/compaction/compaction-tool-result-pruner/src/units/u025a/mod.rs:1-3`, image offload `rust/crates/compaction/compaction-image-offload/src/units/u034a/mod.rs:1-3`, `/compact` `rust/crates/compaction/command-compact/src/units/u037a/mod.rs:1-3`, token meter `rust/crates/llm/token-meter/src/units/u090b/mod.rs:1-3`, core session units `rust/crates/core/session/src/units/u023a/mod.rs:1-3`, `u023b/mod.rs:1-3`, `u023c/mod.rs:1-3`, and the agent-loop unit `rust/crates/core/agent-loop/src/units/u029a/mod.rs:1-3`.
2. Rust knows the compaction and image event names (`rust/crates/core/src/events.rs:16-82`) and validates row-local envelope shape (`rust/crates/core/src/events.rs:367-450`), but the source comment says replacement-range checks remain with the journal owner (`rust/crates/core/src/events.rs:367-372`). No production Rust `foldSurface`, `SurfaceManager`, `deriveEventMessage`, `deriveMessages`, `replaceGeneration`, `contentGeneration`, or tool-pairing implementation was found.
3. The Rust agent-loop driver commits inputs, headers, assistant settlements, tool calls/results, and boundaries through `TurnSession` (`rust/crates/core/agent-loop/src/driver.rs:12-55,126-227,322-419`). `TurnSession` is a trait only (`rust/crates/core/agent-loop/src/contracts.rs:434-448`); no production implementation of `current_header` or `model_messages` was found outside tests.
4. The current Rust driver `ContentBlock` has only `Text`, `Reasoning`, and `ToolCall` (`rust/crates/core/agent-loop/src/contracts.rs:208-215`). It cannot represent the oracle's image or file blocks (`packages/llm/llm/src/types.ts:139-157`).
5. The current Rust `ModelRequest` has `session_id`, `position`, `header`, and `messages`, but no tool-history field (`rust/crates/core/agent-loop/src/contracts.rs:164-170`). The driver logs request headers at `rust/crates/core/agent-loop/src/driver.rs:184-208`; the inspected driver has no `agent/pre-step`, `agent/request-error`, runtime-context, system-update, or `request/context` emission path.

## Oracle behavior that must be preserved

### Compaction transaction and surface semantics

- `compaction/start`, `summary`, `end`, and `prune` are log-only. The model-visible summary is a separate replacement `user/message`; `compaction/summary` carries the exact shadowed range/seqs/token count and model-call facts (`packages/compaction/compaction/src/types.ts:19-89`).
- `shadowedRange` is a surface-position span, not a numeric interval; after replacements, `start` can be greater than `end`, so `shadowedSeqs` is authoritative (`packages/compaction/compaction/src/types.ts:108-119`).
- The initial system head is protected and range edges must not split tool-call/result pairs (`packages/compaction/compaction-basic/src/region.ts:337-364`; `packages/compaction/compaction/src/tool-pairing.ts:104-126`).
- The transaction order is `compaction/start`, asynchronous summarization, `compaction/summary`, replacement `user/message`, then `compaction/end`; failure after start attempts one error-carrying end (`packages/compaction/compaction-basic/src/region.ts:174-277,476-535`).
- v4 relationship validation rejects overlapping compactions, mismatched owners, repeated summaries, successful end without a summary, non-exact spans, protected-head compaction, and turn boundaries crossing open compactions (`packages/session/session-format-v3-to-v4/src/relationships.ts:226-327`).

### Token accounting

- Fixed heuristic: 4 UTF-16 code units per token, 4 block overhead, 4 role overhead (`packages/llm/token-meter/src/estimate.ts:12-19`). Text/reasoning use string length plus block overhead; tool calls price name and arguments separately; system messages use trimmed joined text without per-block overhead (`packages/llm/token-meter/src/estimate.ts:42-104`).
- `measure()` route-prices images/files, can reuse provider usage as an anchor only for a matching canonical header and only when usage covers the route-priced anchor, and otherwise reprices the envelope plus current surface (`packages/llm/token-meter/src/index.ts:130-196`; `packages/llm/token-meter/src/route-pricing.ts:32-76`).
- The O(1) context-pressure fold depends on exact shadow-price adjacency. A mismatched armed claim fails loud; an unclaimed historical replacement folds zero-delta and can drift (`packages/llm/token-meter/src/surface-projection.ts:46-95`).
- Provider pressure is prompt-side input plus cache read/write, while `projectedTokens` adjusts the last sample by surface movement (`packages/llm/token-meter/src/usage-projection.ts:147-213`).

### Context assembly and model-visible/logged parity

- TS pre-step assembles system prompt, resolves tools, admits runtime context, runs `agent/pre-step`, commits system updates and user messages, then derives a frozen request from `session.deriveMessages()`; the request has no separate `system` field (`packages/core/agent-loop/src/agent.ts:286-320,431-470,645-733`; `packages/core/session/src/surface.ts:200-211`).
- Runtime context is a user-message snapshot, and newer snapshots explicitly supersede facts retained in summaries (`packages/core/agent-loop/src/runtime-context.ts:69-92`).
- The default summarizer replays system head, tools, and selected messages, then appends the exact compaction instruction as a final user message to reuse prefix cache; the LLM call includes `toolHistory`, `purpose:'compaction'`, `maxTokens`, `sessionId`, and cancellation (`packages/compaction/compaction-basic/src/region.ts:538-568`; `packages/compaction/compaction-basic/src/summarizer.ts:28-75,124-179`).
- Summary output must be text-only and the framed replacement must be smaller than the route-priced shadowed span (`packages/compaction/compaction-basic/src/summarizer.ts:186-219`; `packages/compaction/compaction-basic/src/region.ts:416-428`).

### Pruning and image offload

- Tool-result pruning defaults: threshold 8192, head 4096, tail 1024 Unicode code points, marker length 39 (`packages/compaction/compaction-tool-result-pruner/src/config.ts:6-14`). It measures Unicode code points, slices without splitting surrogate pairs, preserves non-text blocks, changes only content, and writes adjacent `compaction/prune` plus single-node replacement (`packages/compaction/compaction-tool-result-pruner/src/index.ts:63-181`; `packages/core/session/src/surface.ts:463-491`).
- `image/offload` is a projection event, not a surface replacement. It selects exact image occurrences on current input nodes, preserves node identity, validates indexes, and immutably projects `offloaded:true` (`packages/compaction/compaction-image-offload/src/projection.ts:16-74`; `packages/compaction/compaction-image-offload/src/project-message.ts:13-36`).
- Offloaded images become route-owned placeholder text. DeepSeek gives them zero visual tokens plus the text price (`packages/llm/llm/src/content.ts:105-120,230-260`; `packages/llm/llm-deepseek/src/request-pricing.ts:90-110`).

## Principal risks

1. **Critical — implementation absent.** All relevant compaction/token-meter units are placeholders; no compaction, pruning, offload, pressure measurement, or `/compact` behavior exists.
2. **Critical — surface fold absent.** Without positional replacement folding and message projections, model-visible/logged parity cannot be demonstrated.
3. **Critical — content vocabulary too narrow.** No image/file blocks means image offload and file/image route pricing cannot be represented in the current driver path.
4. **High — extension points absent.** There is no pre-step pressure hook, request-error recovery hook, image-offload retry path, or context-overflow retry path in the inspected Rust driver.
5. **High — Unicode semantics.** Token estimation needs UTF-16 code-unit length; pruning needs Unicode code-point boundaries. Rust `str.len()` is bytes and `chars().count()` is scalar count, so a naive port is wrong for one of those two contracts.
6. **High — shadow-price consensus.** Metering adjacency, exact positional ranges, and nonmonotonic sequence semantics are consensus-critical; mistakes either drift silently for old-style replacements or fail replay for mismatched claims.
7. **High — lifecycle atomicity.** Lock brackets, error ends, manual turn-null ownership, system-head protection, and tool-pairing balance must be implemented together, not approximated independently.
8. **Medium — request metadata gap.** Current Rust driver does not emit oracle-equivalent cache-series marks or `request/context`, so token-pressure denominator and model-switch behavior cannot yet be replayed.
9. **Medium — pruning progress is not token-monotonic in edge cases.** It is character-monotonic; rounded fixed-token estimates can stay equal for tiny custom budgets/astral text. Fixture F10 pins this.
10. **Verified fact with inferred impact — no memory-pressure trigger.** The oracle's `pressure` trigger is token pressure (`packages/compaction/compaction/src/index.ts:31-33`), and no memory-pressure coupling was found in either tree. The inference is only that Rust should not invent one as parity behavior. Measurement is documented as O(surface) and cloning positional nodes per call (`packages/llm/token-meter/src/index.ts:130-150`), so large surfaces can still create CPU/memory cost; benchmark validation belongs to the separate OOM/memory lane.

## Fixture map

- F01-F04: fixed estimator and Unicode counting.
- F05-F08: shadow-price fold, mismatches, historical zero-delta replacements, positional/nonmonotonic ranges.
- F09-F10: default and Unicode-edge tool-result pruning.
- F11-F12: image offload projection and route pricing.
- F13: context-overflow prune/compact/retry ordering.
- F14: compaction transaction ordering and shrink guard.
- F15: exact request reconstruction from committed surface.
- F16: tool-call/result pairing boundaries.

These fixtures are intentionally implementation-neutral JSON. They are not placeholder production modules and do not prescribe Rust module layout.
