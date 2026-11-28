# Persistence roundtrip and migration verification

Lane: `persistence-roundtrip-migration`  
Owner scope: WTB-010, WTB-011, WTB-012  
Result: **partial verification; no production fix committed** because every remaining confirmed defect is in vm4-owned central backend/catalog integration scope.

## Baselines compared

- Original central baseline: `/Users/devin/dsh-main-2de7`, commit `2de7d16d3d19438955e0dcc1b713f49cf266c4b7` (read-only).
- vm4 pre-merge comparison: `/Users/devin/dsh-vm4-9a2c28a3`, commit `9a2c28a32f5573dcb0fc010488c2c97266f7355d` (read-only).
- Final post-merge baseline: `/Users/devin/dsh-main-3e492`, commit `3e49246a50e10651a1e3444c3a977719dcd70068` (read-only).
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` (read-only).

No shared checkout or oracle was edited. No fix branch/worktree was created.

## Focused validation run

Artifact-local probes are in `harness/` and `harness-postmerge/`. Logs are in `evidence/`.

Commands/evidence:

1. Original baseline package tests:
   - `cargo test --manifest-path /Users/devin/dsh-main-2de7/rust/Cargo.toml -p dsh-session-session-persistence-jsonl --lib` using artifact target dir; `evidence/cargo-test-jsonl-main.log`: 33/33 passed.
   - `cargo test --manifest-path /Users/devin/dsh-main-2de7/rust/Cargo.toml -p dsh-session-session-persistence-sqlite --lib` using artifact target dir; `evidence/cargo-test-sqlite-main.log`: 15/15 passed.
   - `cargo test --manifest-path /Users/devin/dsh-main-2de7/rust/Cargo.toml -p dsh-session-session-format-catalog --lib` using artifact target dir; `evidence/cargo-test-format-catalog-main.log`: 5/5 passed.
2. Original baseline focused probe:
   - `cargo run --manifest-path .../harness/Cargo.toml` using artifact target dir; `evidence/focused-probe-main.log`.
3. Post-merge package tests:
   - package-scoped persistence crate tests from `/Users/devin/dsh-main-3e492/rust` using artifact target dir; `evidence/cargo-test-persistence-postmerge.log`: JSONL 33/33 and SQLite 15/15 passed.
4. Post-merge focused probe:
   - `cargo run --manifest-path .../harness-postmerge/Cargo.toml` using artifact target dir; `evidence/focused-probe-postmerge.log`.

No broad workspace build/test was run. Artifact-local `target/` and `target-postmerge/` build outputs were removed after validation to satisfy the disk constraint; logs and probe sources remain.

## Behavioral verification results

### JSONL durable persistence (u020b)

Focused probe verified on both baselines:

- create/append/flush/reopen/read roundtrip succeeds;
- concatenated zstd frames decode and unit coverage passes;
- torn-tail recovery unit coverage passes;
- write ownership excludes a second writer;
- fork lineage and `session/end-seed` behavior roundtrip;
- post-merge runtime `create -> fork -> close -> resume` succeeds after correcting the probe expectation: resume of an open turn legitimately appends interrupted `turn/end`, producing parent seqs `[0, 1]`.

Post-merge runtime probe details (`evidence/focused-probe-postmerge.log`):

- child kinds at fork: `turn/start`, `session/end-seed`, `turn/end`;
- `childInheritedAtFork: 1`;
- stored child seqs `[0, 1, 2]`;
- resumed parent seqs `[0, 1]`;
- `runtimeRoundtripOk: true`.

### SQLite durable persistence (u027c)

Focused probe verified on both baselines:

- create/append/flush/reopen/read roundtrip succeeds;
- fork shares immutable prefix and appends private suffix;
- routing marker roundtrip unit coverage passes;
- schema/version validation unit coverage passes;
- write close/live drain unit coverage passes.

Probe summary:

- parent resume seqs `[0, 1, 2]`;
- fork inherited event count `2`;
- fork reopen seqs `[0, 1, 2, 3]`;
- list count `2`;
- `roundtripOk: true`.

### Format catalog behavior

The catalog crate exists and its focused tests pass (5/5), including header/event migration behavior. However, it is not connected to the JSONL backend: `rust/crates/session/session-persistence-jsonl/Cargo.toml` has no dependency on `dsh-session-session-format-catalog`, and no production use of `create_first_party_session_format_catalog` exists in the JSONL backend. The only migration-specific production pieces in the JSONL crate are `u020c` migration-verifier primitives.

## WTB-010: persistence backends not composed into runtime/profile

Original baseline (`2de7d16d3d`): confirmed in the narrower oracle-composition sense. The web app had direct use of u020b, but there was no central Cordis runtime/provider/factory composition for `sessionPersistence`.

Post-merge baseline (`3e49246a50`): **materially addressed** by vm4 central integration:

- `rust/crates/boot/app-boot/src/units/u093a/persistence.rs:45-54` registers both `JsonlSessionPersistencePlugin::PACKAGE_NAME` and `SqliteSessionPersistencePlugin::PACKAGE_NAME` as default backend factories.
- `rust/crates/boot/app-boot/src/units/u093a/mod.rs` calls `register_persistence_backends` during boot.
- `rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs:2779-2808` defines `JsonlSessionPersistencePlugin`; `apply` constructs u020b and calls `runtime::install_in_context`.
- `rust/crates/session/session-persistence-sqlite/src/units/u027c/sqlite.rs:2557-2566` defines `SqliteSessionPersistencePlugin`; `apply` starts the store and calls `runtime::install_in_context`.
- `rust/crates/session/session-persistence/src/runtime.rs` now provides `SessionPersistenceRuntime`, live create/fork/resume/flush/close ownership, and `install_in_context` publication of both `sessionPersistence` and the runtime service.
- `packages/bundle/base/cordis.patch.yml:142-145` includes `@deepseek-ai/dsh-session-persistence-jsonl` in the shared base profile patch with `root: !!js dshHomePath('sessions')`.

Conclusion: WTB-010 was real at the original baseline but is fixed at the post-merge baseline for the shipped JSONL profile composition. SQLite is registered as a factory but intentionally remains opt-in rather than part of the base profile, matching the oracle README.

## WTB-011: JSONL historical-generation migration detected but refused

Confirmed at both baselines and still present at `3e49246a50`.

Focused reproduction:

- A v3 JSONL log is indexed as `MigrationRequired` by `stat` and `list`.
- Opening it fails with:

  `session "legacy-v3" uses log format v3, older than the supported v4, and this build ships no upgrade path for it; historical migration requires the Session format catalog integration hook`

Evidence: `evidence/focused-probe-main.log` and `evidence/focused-probe-postmerge.log`.

Static evidence:

- `rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs:1235-1243` returns unsupported for any source version below v4 and explicitly says historical migration requires the Session format catalog integration hook.
- `rust/crates/session/session-persistence-jsonl/Cargo.toml` has no format-catalog dependency.
- The Rust format catalog does exist at `rust/crates/session/session-format-catalog/src/units/u030c/generated.rs`, including `create_first_party_session_format_catalog`, but is unused by u020b.
- Oracle comparison: `packages/session/session-persistence-jsonl/src/index.ts:522-529` prepares and publishes migrations; `index.ts:762-827` prepares historical logs and child catalog facts; `index.ts:829-840` publishes the prepared migration before write access. `packages/session/session-persistence-jsonl/src/catalog-migration.ts:31-92` collects child facts and validates their physical identities.

Conclusion: **WTB-011 is a confirmed unresolved oracle-parity defect at post-merge**. It was not fixed here because it is central JSONL backend/catalog integration work explicitly assigned to vm4 F05 and spans production migration/publication semantics, not an isolated lane patch.

## WTB-012: divergent JSONL implementation u020a remains exported and rewrites full logs

Confirmed at both baselines and still present at `3e49246a50`.

Static evidence:

- `rust/crates/session/session-persistence-jsonl/src/units/mod.rs:1-3` publicly exports `u020a`, `u020b`, and `u020c`.
- `rust/crates/session/session-persistence-jsonl/src/units/u020a/mod.rs:116-129` implements `write_physical` using `std::fs::write(path, bytes)` after optional whole-buffer compression.
- `u020a/mod.rs:319-339` implements append by reading the complete existing log, appending in memory, and rewriting the entire file in place.

This diverges from the production u020b implementation, which uses generation-aware lazy materialization, independent concatenated zstd frames, write ownership, and torn-tail repair. It also diverges from the oracle durable JSONL semantics.

Conclusion: **WTB-012 is a confirmed unresolved divergent-implementation risk at post-merge**. It was not fixed here because removing/quarantining u020a is backend migration integration work assigned to vm4 F05 and may require coordinated consumer/API decisions.

## Additional confirmed oracle divergence: SQLite legacy JSONL import is not integrated

The oracle SQLite provider imports existing JSONL histories on first open. The Rust SQLite store contains low-level import primitives but no service-level migration coordinator.

Evidence:

- `rust/crates/session/session-persistence-sqlite/src/units/u027c/sqlite.rs:1109-1113` returns `NotFound` when the SQLite database file does not exist.
- `sqlite.rs:1115-1118` returns `NotFound` when no row exists.
- `sqlite.rs:1154-1187` exposes `acquire_session_lease` and `import_legacy`, but a recursive search found no production caller of either function.
- `sqlite.rs:2562-2566` installs `SqliteStore` directly as the persistence backend; no `LegacySessionMigration` equivalent wraps it.
- `rust/crates/session/session-persistence-sqlite/Cargo.toml` has no dependency on `dsh-session-session-persistence-jsonl`.
- Oracle `packages/session/session-persistence-sqlite/src/index.ts:50-51` constructs a JSONL provider and passes it to SQLite persistence; `migration.ts` implements serialized `LegacySessionMigration` using `jsonl.prepare`, `sqlite.acquireSessionLease`, `sqlite.importLegacy`, ownership handoff, publication, and close semantics.

Conclusion: **confirmed unresolved SQLite legacy-import integration defect** in the current Rust baseline. It is additional central backend migration integration scope, so no lane production patch was attempted.

## Divergent implementation risks noted but not promoted to confirmed lane defects

1. Rust JSONL u020b appears to lack the oracle behavior where a read open waits for a closing writer's final drain. This is a static oracle divergence, but I did not dynamically reproduce a lost-final-events scenario. SQLite close in the vm4 runtime does wait for close completion (`sqlite.rs:1077-1096` shows reader close-drain behavior), so the exact cross-backend impact needs dedicated testing.
2. `SessionPersistenceRuntime` has no direct unit tests inside `runtime.rs`. Focused runtime probing passed basic create/fork/close/resume, but broader lifecycle matrix (concurrent create/open, closing writers, failed registration cleanup, attachment worker cancellation) remains under-tested.
3. SQLite still exports both simplified u027b and deep u027c. u027c is the production-composed implementation; u027b is a parallel simplified implementation and should eventually be quarantined or justified like u020a.

## Fix decision

No production fix branch was created. Rationale:

- WTB-011, WTB-012, and the SQLite legacy-import gap are concrete defects, but all lie in vm4-owned central backend/catalog integration scope.
- Implementing them correctly requires cross-crate migration publication, ownership handoff, child catalog facts, verifier integration, and/or deliberate removal/quarantine of exported implementations. That is not an isolated lane-local patch and would duplicate or conflict with central vm4 work.
- No remaining confirmed defect outside that scope was found during focused verification.

Therefore there is no `vm3rem/persistence-roundtrip-migration` branch, no `/Users/devin/dsh-lane-persistence-roundtrip-migration` worktree, no production commit, no push, and no PR.
