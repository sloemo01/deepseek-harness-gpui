# overlap-core-runtime reconciliation

Validation/support analysis only. No production files, crate manifests, ownership files, TypeScript oracle files, or git refs were modified. No compilation was run.

## Inputs and method

- Ownership snapshot: `rust/migration/vm3-support/ownership/dsh-ownership-report.json` / `.md`, generated 2026-11-28T02:57:49Z.
- Lane analyzed read-only: `/Users/devin/repos/deepseek-harness-gpui`, `origin/devin/lane-core-runtime` at `f3a28d24eb6f857d1bcc82d21c8e8bd038e7d4a9`.
- Base used for lane diff: `0d376f500048e17aebc1cd098b1e34ea8d4f93a0`.
- TypeScript oracle inspected read-only at `/Users/devin/repos/deepseek-harness`.
- Regenerate the inventory with:
  `python3 rust/migration/vm3-support/overlap-core-runtime/validate_overlap.py --output rust/migration/vm3-support/overlap-core-runtime/overlap-inventory.json`
  (run from the output-worktree root or pass explicit paths).

## Verified facts

1. The ownership map carves **77 scopes / 84,959 oracle LOC** out of the original `core-runtime` lane into five support owners.
2. The current lane branch modifies **42 of those 77 support-owned scope `mod.rs` files**, representing **53,526 oracle LOC** (63.0% of carved-out oracle LOC). The remaining 35 support scopes are not overlapped by the lane branch.
3. The ownership report is stale relative to the visible branch: it records core-runtime head `49907b495d3c5fbdf23a09b57dee0a10c34967ce`, 21 changed files, and 15 visible overlap files. The analyzed branch is three commits later (`21d6655c`, `7d37a7b1`, `f3a28d24`) and has 74 changed Rust paths. The overlap count is therefore now **42**, not 15.
4. All **42/42** overlapping lane unit modules have **zero references from non-unit sibling Rust code in their own crate** (`validate_overlap.py`, exact same-crate search for `units::<unit>` and `<unit>::`, excluding the target file and `src/units/mod.rs`). They are public parallel implementation surfaces, not crate-internal wired behavior.
5. The lane also changes three crate manifests adjacent to overlapping scopes: `rust/crates/core/agent/Cargo.toml`, `rust/crates/session-query/session-query-sqlite/Cargo.toml`, and `rust/crates/storage/storage-sqlite/Cargo.toml`.
6. The lane adds `rust/migration/lanes.json` (8,583 inserted lines). That is an ownership/migration-map file and must not be merged as part of implementation reconciliation.
7. Direct lane-vs-support-code comparison was not possible in this VM: all five relevant support entries in the ownership report are “sparse rust-only worktree, local commits only, orchestrator integrates locally”; their refs are not present locally or under `origin` in the target checkout (`support-ref-probe.txt`). Behavioral comparison below is therefore lane-vs-TypeScript-oracle, not lane-vs-support implementation.

## Exact overlapping files

### `vm2-core-session-persistence` — 6 overlaps / 14,296 oracle LOC

- `rust/crates/session/session-persistence-jsonl/src/units/u020a/mod.rs`
- `rust/crates/session/session-persistence-sqlite/src/units/u027b/mod.rs`
- `rust/crates/session/session-format-v0-to-v1/src/units/u025a/mod.rs`
- `rust/crates/session/session-format-v1-to-v2/src/units/u042c/mod.rs`
- `rust/crates/session/session-format-v3-to-v4/src/units/u034b/mod.rs`
- `rust/crates/session/session-format/src/units/u034a/mod.rs`

### `vm2-core-agent-loop` — 6 overlaps / 14,275 oracle LOC

- `rust/crates/core/tools/src/units/u022a/mod.rs`
- `rust/crates/core/session/src/units/u023a/mod.rs`
- `rust/crates/core/agent-loop/src/units/u029a/mod.rs`
- `rust/crates/core/agent/src/units/u031b/mod.rs`
- `rust/crates/core/system-prompt/src/units/u042a/mod.rs`
- `rust/crates/core/tool-executor-ptc/src/units/u035b/mod.rs`

### `vm2-core-orchestration` — 3 overlaps / 6,099 oracle LOC

- `rust/crates/session-query/session-query/src/units/u026b/mod.rs`
- `rust/crates/session-query/session-log-export/src/units/u030b/mod.rs`
- `rust/crates/compaction/compaction-basic/src/units/u032a/mod.rs`

### `support-core-context-workspace` — 17 overlaps / 11,697 oracle LOC

- `rust/crates/context/agent-instructions/src/units/u028b/mod.rs`
- `rust/crates/context/file-reference-local/src/units/u030a/mod.rs`
- `rust/crates/context/file-reference/src/units/u039a/mod.rs`
- `rust/crates/context/harness-dev-context/src/units/u033a/mod.rs`
- `rust/crates/context/session-reference/src/units/u035a/mod.rs`
- `rust/crates/context/time-context/src/units/u031a/mod.rs`
- `rust/crates/context/tmux-context/src/units/u024a/mod.rs`
- `rust/crates/goal/command-goal/src/units/u035b/mod.rs`
- `rust/crates/goal/goal-round-driver/src/units/u029b/mod.rs`
- `rust/crates/goal/goal/src/units/u039b/mod.rs`
- `rust/crates/goal/tool-goal/src/units/u037b/mod.rs`
- `rust/crates/session/session-projection-cache/src/units/u031c/mod.rs`
- `rust/crates/session/session-projection/src/units/u038a/mod.rs`
- `rust/crates/session/session-title-first-prompt-llm/src/units/u025c/mod.rs`
- `rust/crates/session/session-title-llm/src/units/u027c/mod.rs`
- `rust/crates/session/session-title/src/units/u037c/mod.rs`
- `rust/crates/workspace/workspace/src/units/u036b/mod.rs`

### `support-core-connectors-storage` — 10 overlaps / 7,159 oracle LOC

- `rust/crates/session-query/session-query-sqlite/src/units/u033b/mod.rs`
- `rust/crates/session/session-format-v2-to-v3/src/units/u027a/mod.rs`
- `rust/crates/settings/settings/src/units/u041a/mod.rs`
- `rust/crates/spill/spill-local/src/units/u038b/mod.rs`
- `rust/crates/spill/spill-policy/src/units/u029b/mod.rs`
- `rust/crates/spill/spill/src/units/u029b/mod.rs`
- `rust/crates/storage/storage-domain/src/units/u032c/mod.rs`
- `rust/crates/storage/storage-json/src/units/u029b/mod.rs`
- `rust/crates/storage/storage-sqlite/src/units/u028c/mod.rs`
- `rust/crates/storage/storage/src/units/u034c/mod.rs`

## Divergent behavior and completeness evidence

These are verified static comparisons against the TypeScript oracle. Line references in backticks are exact paths in the named checkout/ref.

1. **JSONL session persistence is not the oracle’s durable format.**
   - Lane `origin/devin/lane-core-runtime:rust/crates/session/session-persistence-jsonl/src/units/u020a/mod.rs:130-142` creates plaintext lines with `create_new(true)` and returns after `writeln!`; `:162-168` appends bytes and returns after `write_all`; there is no file or directory fsync, permission hardening, compression, rollback, or physical torn-tail truncation. `load` only reports `recovered_torn_tail` (`:171-219`), while `append` appends at the real end of the file. Lock release (`:222-243`) does not authenticate the owner and the append path does not require the lease.
   - Oracle `packages/session/session-persistence-jsonl/src/index.ts:82` defaults to zstd; `format.ts:42-47` uses `.jsonl.zstd` for that mode. Publication uses no-clobber `link()+unlink()` (`index.ts:1415-1430`), exclusive `wx` mode `0o600` (`:1479`), explicit syncs (`:1482`, `:1517`, `:1544`, `:1563`, `:1575`), append rollback (`:1548-1559`), and physical torn-tail truncation (`:1027`, `:1572`).
   - Reconciliation: do not preserve the lane file as a durable backend. Mine only its simple contiguity tests if the support implementation lacks equivalents.

2. **Session-format migrators are skeletal.**
   - Lane `session-format-v0-to-v1/src/units/u025a/mod.rs:1-31` only writes `version` and `seq` and has 31 implementation lines excluding tests. The oracle package has 2,892 physical lines across codec, dispositions, migration, payload validation, relationships, and validation files (see inventory). Equivalent ratios: v1→v2 0.025, v2→v3 0.036, v3→v4 0.017.
   - Reconciliation: support implementations must be authoritative. The lane versions omit released-format validation/artifact-relationship semantics and are unsafe as compatibility implementations.

3. **Agent-loop inbox/runtime context diverges in durable and model-visible behavior.**
   - Lane `core/agent-loop/src/units/u029a/mod.rs:47-183` is an in-memory two-lane inbox with `insert`, fixed boundary claims, and clear; it lacks the oracle’s durable splice projection/facade and operations such as general splice, prepend, replace, remove, inserted/discarded/claimed dispatch. Oracle `packages/core/agent-loop/src/inbox.ts:73` defines `ReactLoopInbox`; general splice/mutation is at `:121-221`, prepend `:129`, replace `:139`.
   - Lane runtime context (`u029a/mod.rs:184-219`) formats `[name]\ntext`, uses exact lowercase `</system-reminder>` replacement only, and uses `Current runtime context:` / `Updated runtime context:`. Oracle `runtime-context.ts:37` is a session projection; `:80-88` uses different exact introductory text, joins `section.text` without `[name]`, escapes a case-insensitive closing-tag regex at `:84`, and creates source-attributed user messages at `:88`.
   - Lane assistant streaming (`u029a/mod.rs:226-250`) is only a revision/index tracker; oracle `assistant-stream.ts` owns chunk accumulation, block assembly, settlement/abandonment, usage, finish, and replay state.
   - Reconciliation: these are not mergeable equivalents. Preserve support/oracle durable event and exact model-visible text semantics.

4. **Core session validation is materially narrower.**
   - Lane `core/session/src/units/u023a/mod.rs:80-160` implements only selected request-header/tool-result/lossless-number checks and simplified surface derivation. `append_many` (`:486-555`) validates those checks, commits, then uses `catch_unwind` and discards observer panics without logging at `:545-548`.
   - Oracle `packages/core/session/src/index.ts:552-607` performs typed snapshotting and batch surface preparation (`surfaceManager.prepareBatch` at `:591`); `validation.ts` contains detailed envelope, LLM shape, adapter-default, and restore validation (`:94`, `:132`, `:153`, `:192`).
   - Reconciliation: support implementation/oracle semantics must win. The lane version may reject too little and cannot prove replay-equivalent surface behavior.

5. **JSON storage omits durability and key-safety enforcement.**
   - Lane `storage/storage-json/src/units/u029b/mod.rs:45-65` writes temp+rename but no file/fsync, directory fsync, or mode `0o600`. `record_path` interpolates `key` directly into a path at `:166-168`; the public write/read surface (`:170-207`) has no declared-table validation, safe-key validation, `loadAll`, legacy bootstrap, global slot, delete batching/restoration, close/drain, or explicit backup operation.
   - Oracle `packages/storage/storage-json/src/atomic.ts:24-35` fsyncs file and parent directory. `per-record-unit.ts:40` enforces `[a-zA-Z0-9_-]+`; bootstrap is `:102-153`; batch deletion/restoration is `:240-299`; backup is `:305`; global write is `:315`.
   - Reconciliation: the lane implementation must not be retained for writable storage. Its direct-key path construction is a path traversal hazard if reused.

6. **Settings secret redaction is structurally incompatible.**
   - Lane `settings/settings/src/units/u041a/mod.rs:125-136` redacts only exact dotted object paths and replaces values with `"***"`; registration is manual at `:171`.
   - Oracle `packages/settings/settings/src/redact.ts:53` uses schema `role('secret')`; handles object/dict/array/union/transform structure (`:69-92`) and returns removed secrets plus set/unset metadata in `redactSecrets` (`:106-119`).
   - Reconciliation: replacing with `"***"` and missing array/union positions is wire/security incompatible. Use the support implementation that preserves schema-directed removal semantics.

7. **Time context is only a formatter, not the plugin behavior.**
   - Lane `context/time-context/src/units/u031a/mod.rs:8-12` emits `Current UTC time: ...` and falls back to the Unix epoch on invalid milliseconds.
   - Oracle `packages/context/time-context/src/index.ts:98-113` emits `Time sampled while preparing turn ..., step ...` plus browser-zone and elapsed-since-preceding-context lines; plugin registration/configuration begins at `:133`, default refresh is 10 minutes at `:135`, durable projection registration is at `:158`, and source-attributed user messages are created around `:236`.
   - Reconciliation: the lane version is model-visible incompatible and lacks admission/scheduling semantics.

8. **Workspace is an in-memory subset.**
   - Lane `workspace/workspace/src/units/u036b/mod.rs:94-121` stores records in `Arc<RwLock>` memory; creation starts at `:114`, archive/pin operations at `:169`/`:195`. It has no durable domain write chain, unknown-session verification, activity waterfall, stop/follow-up event integration, reorder, or entity host behavior.
   - Oracle `packages/workspace/workspace/src/index.ts` defines those errors/events and the durable `WorkspaceRegistry`; activity/stop event contracts appear around `:129-174`.
   - Reconciliation: support implementation must own this scope; lane logic can at most inform pure ordering/mutual-exclusion tests.

## Completeness assessment

- Exact API completeness cannot be inferred from line counts. However, after excluding `#[cfg(test)]` tails, many overlapping lane files are very small relative to their oracle packages. Examples from `overlap-inventory.json`: session JSONL 246 implementation lines vs 5,244 oracle lines (0.047), core agent-loop 252/2,066 (0.122), core session 653/3,786 (0.173), core tools 478/3,811 (0.125), context time 13/391 (0.033), v0→v1 migration 31/2,892 (0.011).
- No overlapping lane file contains `todo!` or `unimplemented!`; the few `panic!` markers found are in unit tests. This does not offset the missing behavior above.
- Because all overlap files are unreferenced by same-crate non-unit code, their presence does not prove product integration. This is verified for crate-internal wiring; external consumers are still theoretically possible because `units` modules are public.

## Merge/reconciliation guidance

1. **Regenerate ownership before integration.** The copied ownership snapshot is already stale for `core-runtime`; the current branch overlap expanded from 15 to 42 files.
2. **Use support owners as the only implementation source for the 42 overlapping scopes.** Do not merge lane `mod.rs` versions wholesale or keep both as parallel APIs.
3. **Drop lane overlap modules unless a direct support diff identifies a uniquely useful test or helper.** Since crate-internal reference count is zero for all 42, removal should not disturb crate-internal call sites; verify external references before final integration because the modules are public.
4. **Preserve non-overlapping core-runtime retained scopes separately.** Of 74 changed Rust paths, 32 are not overlap `mod.rs` files: 28 retained-scope `mod.rs` files, 3 manifests, and `rust/migration/lanes.json`.
5. **Treat manifests as integration-only conflict surfaces.** The lane’s three one-line dependency additions may still be needed (`dsh-core` for core agent, `rusqlite` for two SQLite crates), but ownership rules require deliberate union/review against support branch manifests rather than branch-level merge.
6. **Never merge lane `rust/migration/lanes.json`.** Use the orchestrator’s authoritative ownership files.
7. **Require behavior evidence before accepting either side.** Minimum gate for overlapping durable/model-visible scopes: oracle-derived tests for exact event payloads/model text, crash-durability and recovery behavior for persistence/storage, schema redaction tests for settings, and session-format round-trip/validation tests for every migration generation.
8. **Do not compile or integrate in this support output worktree.** This report is static and intentionally does not validate compileability.

## Artifacts

- `overlap-inventory.json` — complete machine-readable inventory of all 77 carved-out scopes, oracle files/line counts, overlap state, lane module metrics, size ratios, reference counts, support-owner metadata, and branch/report head divergence.
- `overlap-scopes.csv` — flat review table for all 77 scopes.
- `validate_overlap.py` — stdlib-only read-only regenerator/validator; syntax-checked with `python3 -m py_compile` and executed once to produce the JSON.
- `support-ref-probe.txt` — exact read-only git ref probes demonstrating that the five support implementation refs are unavailable in this VM.
