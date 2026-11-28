# StatsPills, usage popover, context/compaction indicator audit

Audit baseline: `fe4a6a311b4462f759e848d44f13435995e67ab2` (`fe4a6a311b`). Lane: `statspills-usage-popover`.

## Method

Read-only static comparison of the TypeScript oracle in `/Users/devin/repos/deepseek-harness` against the Rust rewrite checkout in `/Users/devin/dsh-integrated-audit-fe4a6a311b`. I traced the production GPUI path from `rust/apps/dsh-gpui/src/main.rs` through conversation assembly, projection publication, composer rendering, turn tails, usage dialogs, and compaction rows. I did not edit production files and did not run cargo check/build/test.

I ran the checkout's unmodified conversion tools against the three oracle UI sources:

- `packages/client/ui-chat/src/client/chat/StatsPills.tsx`
- `packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx`
- `packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx`

Outputs:

- `statspills-contextmeter-ir.json` — extraction IR for 3 files.
- `skeletons/` — 15 behavior-bearing functions and 12 JSX roots identified by `ts2rust-skeleton.mjs`.
- `evidence-snippets.txt` — exact numbered source excerpts.
- `symbol-scan.json` — positive/negative symbol evidence across Rust production and migration crates.
- `behavior-matrix.csv` — oracle-vs-Rust behavior matrix.
- `structured-output.json` — machine-readable findings.

## Headline conclusion

The integrated GPUI shell does not currently wire this feature family end to end. `rust/apps/dsh-gpui/src/main.rs:3671-3747` builds a composer card with only editor/add/send controls and no dock row. `main.rs:23` imports only the simplified `u115a::transcript` row pipeline, whose row enum has no statistics, context-meter, turn-usage, or compaction variant. Meanwhile the data-plane projection units are not registered in shipped Rust bundles. Several richer migration fragments exist, but they are orphaned, mutually incompatible, or behaviorally shallow.

## Counts

- Total defects: 9
- Critical: 4
- High: 3
- Medium: 2
- Low: 0

## Exact findings

### Critical

1. **SP-001 — Composer StatsPills are absent.** Oracle `InputBar.tsx:598-603` renders `conversation.composer.dock`; `StatsPills.tsx:251-348` implements activity and usage pills with detailed dialogs. Rust `u120a/mod.rs:182-200` only names `ActivityPill`/`UsagePill` in static slot metadata; those component names occur nowhere else. The production composer has no dock, no projection reads, no `derive_stats`, no pill/dialog implementation.
2. **SP-002 — Context occupancy meter is orphaned.** Oracle `ContextMeter.tsx:56-173` reads `contextPressure`/`contextBreakdown` and renders the ring plus breakdown popover. Rust `render_context_meter` exists only as a definition/re-export (`symbol-scan.json`) and is never called by the GPUI shell. Two incompatible context-pressure facades exist in `u117c` and `u121c`.
3. **SP-003 — Projection data plane is not registered or published.** Oracle token-meter registers measurement, tokenUsage, contextPressure, and contextBreakdown (`token-meter/src/index.ts:105-108`); session-stats registers `sessionStats` (`session-stats/src/index.ts:29`). Rust bundle manifests omit both crates; neither crate implements/registers `SessionProjection`; `ProjectionRegistry::new` appears only in tests.
4. **SP-005 — Production transcript drops per-turn accounting.** Oracle derives exact turn usage in `turn-tail.ts` and renders `TurnUsagePanel`. Rust production uses `u115a::transcript::rows` (`main.rs:23,3926-3957`), whose `Row` enum at `transcript.rs:18-47` has no turn-tail/usage surface. Richer `u116b`/`u116c` fragments are not connected.

### High

5. **SP-004 — Token-meter semantics are wrong/incomplete.** Rust `u090b/mod.rs:197-235` is a naive cumulative helper: no retry replacement slots, no latest-sample-plus-signed-surface-delta pressure model, no capacity state, no compaction claims, and no contextBreakdown fold. Oracle behavior is in `usage-projection.ts:111-213` and `breakdown-projection.ts:493-533`.
6. **SP-006 — Compaction indicators are omitted and underlying wiring is wrong/dead.** The live transcript ignores `ConversationNode::Compaction`; the assembler emits at `compaction/summary` instead of the replacement checkpoint and reads nonexistent `shadowedItemCount` rather than `shadowedSeqs.length`; `OpenCompaction` has no handler outside `u115a/view.rs`.
7. **SP-007 — Retry/attempt stream usage extraction is wrong.** Oracle usage chunks are nested as `{type:"chunk", chunk:{type:"usage",usage}}`; Rust `u116c/turn_tail.rs:69-75` looks for a top-level `kind == "usage"`, so embedded usage is never found.

### Medium

8. **SP-008 — Heuristic estimator edge cases diverge.** Rust charges empty system prompts/tools, drops non-text system blocks, and does not mirror image offload structural pricing. Oracle exact behavior is `token-meter/src/estimate.ts:55-112`.
9. **SP-009 — Parallel incompatible contracts fragment integration.** Context pressure is independently modeled as `u64` in `u117c` and `f64` in `u121c`; chat compaction/node contracts differ between `ui-core`, `u116c`, and consumers. There is no canonical serialized contract or adapter layer.

## Prioritized remediation lanes

1. **RS-1 Projection registration/publication (xlarge)** — unblock every UI lane: implement trait adapters, registration, folding, checkpointing, and frame publication for `sessionStats` and token-meter.
2. **RS-2 Token-meter semantics (xlarge)** — port exact tokenUsage/contextPressure/contextBreakdown folds and estimator behavior with replay fixtures.
3. **RS-3 Composer StatsPills (large)** — implement native activity/usage pills, compact/detailed modes, exact dialogs, and dock composition.
4. **RS-4 Context meter (medium)** — canonicalize types and integrate the meter/popover with live frames, dismissal, positioning, and accessibility.
5. **RS-5 Turn usage (large)** — bridge rich turn-tail nodes into production and fix embedded-stream usage extraction.
6. **RS-6 Compaction indicators (large)** — correct checkpoint correlation/count/position and wire preview opening.
7. **RS-7 Contract consolidation (medium)** — remove duplicate incompatible facades behind canonical serialized contracts and narrow adapters.

## Validation notes

This was a static integrated-head audit. No cargo compilation or runtime browser/GPUI launch was performed. Negative-space claims are backed by the exact scans in `symbol-scan.json`; positive behavior comparison is in `behavior-matrix.csv`; copied line-numbered evidence is in `evidence-snippets.txt`.
