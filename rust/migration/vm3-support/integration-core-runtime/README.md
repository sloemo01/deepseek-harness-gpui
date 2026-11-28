# Core-runtime integration readiness audit

Lane: `integration-core-runtime`. This is read-only validation/support output; it does not modify implementation scopes, manifests, ownership files, TypeScript sources, git refs, or build artifacts.

## Verdict

`origin/devin/lane-core-runtime` at `f3a28d24eb6f857d1bcc82d21c8e8bd038e7d4a9` is **not integration-ready**. The immediate blocker is a stale `rust/Cargo.lock` for three edited core-runtime manifests. The larger integration risk is that most landed unit implementations are isolated behind generated `units` modules and several core/session contracts diverge from the TypeScript oracle and from the richer Rust facade modules already in the tree.

No compilation was run, by design. “Compile blocker” below means a static locked-Cargo or module-reachability finding, not a rustc-confirmed diagnostic.

## Inputs and method

- Rewrite checkout inspected read-only: `/Users/devin/repos/deepseek-harness-gpui`
- TypeScript oracle inspected read-only: `/Users/devin/repos/deepseek-harness`
- Ownership inputs: `../ownership/dsh-ownership-report.md`, `lanes.json`, `shared-support-assignments.json`
- Branch inspected directly from git objects: `origin/devin/lane-core-runtime`
- Reproduce the machine report: `python3 analyze_core_runtime.py` from this directory. The script only reads git objects and rewrites the two report files beside itself.

## Verified facts

### Coverage and ownership state

- `core-runtime` owns 105 package target scopes/crates in `lanes.json`; 70 scope `mod.rs` files changed on the branch and **35 remain exact scaffold placeholders** (`Replace this placeholder`, each 3 lines). The full list is in `core_runtime_integration_report.json` under `verified_facts.core_lane.scopes`.
- Ownership assignments overlap work already present on the branch:
  - `vm2-core-agent-loop`: 6/6 assigned scopes already changed.
  - `vm2-core-session-persistence`: 6/6 already changed.
  - `vm2-core-orchestration`: 3/5 already changed.
  - `support-core-connectors-storage`: 10/28 already changed.
  - `support-core-context-workspace`: 17/32 already changed.
  Treat those implementations as provisional until the owning support lanes arbitrate them; do not merge them as final merely because they are present.
- No `vm2-core-*` or `support-core-*` git refs are visible in the inspected repository, so their independent outputs could not be compared.
- `dsh-ownership-report.md` lines 4-6 explicitly prohibit implementation work in owned scopes and directs extra agents toward integration/validation work.

### Locked-mode compile blockers and manifest state

`rust/Cargo.lock` on `lane-core-runtime` does not contain dependency edges required by edited manifests:

| Manifest dependency | Manifest evidence | Lock evidence |
| --- | --- | --- |
| `dsh-core` in `rust/crates/core/agent/Cargo.toml` | line 9 | `dsh-core-agent` lock entry at `rust/Cargo.lock` lines 2598-2603 has only `dsh-prelude`, `serde` |
| `rusqlite` in `rust/crates/session-query/session-query-sqlite/Cargo.toml` | line 10 | lock entry lines 3761-3765 has only `dsh-prelude` |
| `rusqlite` in `rust/crates/storage/storage-sqlite/Cargo.toml` | line 10 | lock entry lines 4143-4147 has only `dsh-prelude` |

Cross-branch static lock scan found the same class of blocker outside this lane: `plugin-apps-shell` has 16 edited manifests missing 54 lock dependency edges; `ui-conversation-tools` has 25 edited manifests missing 106. `api-model`, `experimental-a`, and `experimental-b` updated their lock entries consistently. Details are machine-readable under `verified_facts.manifests.lock_consistency_by_lane`.

Other manifest facts:

- All 105 core target crates are declared workspace members; no duplicate package names across workspace manifest paths were detected.
- `rust/migration/lanes.json` differs from `main` in every lane branch but is the **same blob** in all eight branches, so it is a coordination artifact rather than an expected content conflict.
- `rust/Cargo.lock` is edited independently by `api-model`, `experimental-a`, and `experimental-b`; lock reconciliation still needs one owner at assembly time.
- No exact implementation file overlap was detected among the eight lane diffs, excluding the shared lock/lanes files above.

### Module exports and reachability

- In the core-runtime target crates, every textual `mod child;` declaration resolves to an existing file: zero missing declared child modules.
- Core-runtime itself has zero orphaned changed leaf files.
- `api-model` has seven unreachable leaf files under `rust/crates/llm/llm/src/units/u085a/`: `assembler.rs`, `call_config.rs`, `content.rs`, `error.rs`, `message.rs`, `retry.rs`, and `types.rs`. The parent `u085a/mod.rs` remains the 3-line placeholder and declares none of them, so rustc cannot reach these files. This blocks use of the LLM vocabulary even though the files exist.
- All 105 core target crates expose `pub mod units;` but none has a `pub use units::...` root re-export. This is not automatically a compile defect—the generated layout is intentional—but it means consumer-facing facades are not established. Several crates do have hand-written non-unit facades; those are the surfaces that need reconciliation.
- Exact Rust path scan found only 3 of 105 core-lane crates referenced outside their own crate: `dsh_core_agent`, `dsh_session_session_format`, and `dsh_session_session_persistence`. 102 have no external textual reference. No app/profile wiring was found.
- The core-lane Cargo dependency graph has only 11 internal edges and 8 nodes with edges; 98/105 target crates have no internal core-lane edge. Actual edges are in the JSON and confirm this narrow order: `core/agent -> core`; `core/agent-loop -> core` and `core/agent`; `core/session -> core`; `session-format` and `session-persistence -> core`; JSONL -> core/format/persistence; SQLite -> core/persistence.

### Session/event contract comparison

Positive verified fact: `KNOWN_SESSION_EVENT_TYPES` in `rust/crates/core/src/events.rs` exactly matches the 65 oracle event names in `packages/core/session/src/known-event-types.ts`.

Verified mismatches/risks:

1. **Message vocabulary is incompatible.** Rust `Message` at `rust/crates/core/src/events.rs` lines 481-487 is only `{ role, content: Value, name? }`. Oracle messages require `id`, typed content blocks, and `source` at `packages/llm/llm/src/message.ts` lines 163-172; tool messages add `toolCallId`/`isError` at lines 197-204.
2. **Turn-end reasons are incomplete.** Rust `TurnEndReason` at `rust/crates/core/agent-loop/src/contracts.rs` lines 49-56 has only completed/max-tokens/aborted/error. Oracle `packages/core/session/src/types.ts` lines 216-248 also requires blocked, interrupted, forked, and a legacy cancellation cause.
3. **Request configuration is lossy.** Rust `ModelRoute`/`RequestHeader` at `contracts.rs` lines 123-155 lacks `temperature`, `stop`, and `adapterDefaults`; `HeaderReason` lines 157-162 lacks `series`. Oracle `packages/llm/llm/src/call-config.ts` lines 15-33 and 53-56 defines the missing config/defaults, and `types.ts` lines 281-289 includes the series reason.
4. **Request-header validation checks the wrong object level.** Rust `validate_request_header_data` reads top-level `system`, `tools`, and `adapterDefaults` at `rust/crates/core/session/src/units/u023a/mod.rs` lines 80-105. The oracle event shape nests these under `data.header` (`types.ts` lines 405-410) and validation reads `headerRecord['adapterDefaults']` (`validation.ts` lines 143-156).
5. **Cancellation is duplicated and cannot represent legacy durable records.** `CancelCause` exists in `rust/crates/core/agent/src/cancellation.rs` lines 5-12 while a distinct same-shaped `AgentCancelCause` exists in `rust/crates/core/src/events.rs` lines 453-461; neither admits `kind: "legacy"`. Oracle `types.ts` lines 203-211 distinguishes `AgentCancelCause` from `TurnEndCancelCause`, which adds legacy.
6. **Seed-state naming differs.** Rust `SessionSeedEventState` at `rust/crates/core/src/session_header.rs` lines 24-30 serializes `detached/frozen`; oracle `types.ts` lines 177-181 uses `detached/shared-frozen`.
7. **The JSONL unit writes a non-oracle physical format.** `rust/crates/session/session-persistence-jsonl/src/units/u020a/mod.rs` lines 15-39 define a header without `type: "session"`, `id`, `cwd`, `origin`, `delegationDepth`, or `agentPreset`, and event rows omit `sourceEventSeqs`. Lines 97-118 place logs at `<root>/v4/<sessionId>.jsonl`. The oracle header contract is `packages/session/session-persistence-jsonl/src/format.ts` lines 83-98, and oracle paths are project/session generation paths at lines 267-288.
8. **Parallel persistence abstractions are type-incompatible.** The unit `rust/crates/session/session-persistence/src/units/u034c/mod.rs` defines its own durable header/event types and `SessionPersistenceError`; the existing facade `src/errors.rs` and JSONL codec `src/codec.rs` lines 6-22 use canonical `EventEnvelope`, `SessionHeader`, and a different error type. Integrating both without one owner will produce incompatible service seams.

## Recommended integration order

This ordering is inference from the verified graph plus `rust/migration/fusion/rust-gpui-integration-plan.md` lines 80-84, not a claim of current completion:

1. Freeze contract ownership in `dsh-core`/`dsh-prelude`: message, cancellation, request header, event envelope, seed state, and session persistence types. Resolve duplicates before adding adapters.
2. Repair and land model vocabulary from `api-model`; first make the seven `u085a` child modules reachable. Do not wire it to agent-loop until the duplicate message/config/ID types are unified.
3. Regenerate/reconcile lockfiles, then integrate `dsh-core` → `session-format`/`session-persistence` → JSONL/SQLite, and `core/agent` → `core/agent-loop`.
4. Replace or adapterize provisional unit-local persistence implementations against the canonical facades before reading or writing released session data.
5. Integrate execution providers from `ui-conversation-tools` after its lock state is fixed; then integrate boot/profile composition from `plugin-apps-shell`.
6. Prove one native host turn before broad GPUI/UI assembly, per the integration plan.

A CSV version is in `integration_order.csv`.

## Gaps

- No rustc/cargo execution was performed, so there may be additional type errors inside changed Rust files.
- The unreachable `api-model` files were inspected textually but not type-checked.
- No vm2/support implementation refs were visible, so overlap analysis compares assignments to `lane-core-runtime` only.
- Runtime behavior, migration fixtures, compression, locking, crash recovery, and cross-platform path behavior remain unvalidated.
