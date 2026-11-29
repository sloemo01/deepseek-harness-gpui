# memory-base-light static analysis at 2675a9d

Scope: exact candidate source only via `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:<path>` plus the clean exact-candidate runtime worktree `/Users/devin/dsh41-integrated-build` (`rev-parse HEAD` = the same commit, `status --short` empty). No product source edited.

## Product budget / harness oracle-in-tree

- `rust/migration/fusion/oom-and-operational-issue-research.md:7`: Nehal's explicit product target is base/light-use below **150 MiB RSS**, no uncontrolled spillover/hidden growth; validation must include base-app RSS, quiescent growth, bounded state, and process-tree cleanup.
- `rust/migration/validation/memory-rss-harness/src/lib.rs:3-7`: harness launches the real `dsh-gpui` shell plus real `dsh` host in an isolated profile and uses process boundaries because the 150 MiB budget is whole-app RSS.
- `rust/migration/validation/memory-rss-harness/src/lib.rs:17-18`: `DEFAULT_TOTAL_RSS_BUDGET_MIB = 150.0`; `DEFAULT_QUIESCENT_GROWTH_BUDGET_MIB = 16.0`.
- `rust/migration/validation/memory-rss-harness/src/lib.rs:290-291`: gate flow is the real desktop base/light-use boot: shell launch, supervised host startup, profile/workspace initialization, idle settling, teardown.
- `git diff b94d86436..2675a9da -- rust/migration/validation/memory-rss-harness rust/migration/fusion/oom-and-operational-issue-research.md` is empty: the target and harness semantics did not change after fleet40.

## TypeScript oracle comparison

No TypeScript/React oracle benchmark budgets whole-app fresh-boot RSS. The oracle architecture is Node/Electron-class, so its whole-tree floor is structurally different. Mechanical oracle facts used here:

- `apps/desktop/README.md:125`: the Desktop application must run without a system Node.js or pnpm installation; package operations use bundled pnpm/Electron Node.
- `apps/desktop/README.md:126`: core installation at startup is rejected because it adds work even offline; `app.asar/dsh` carries a complete production dependency tree and profiles install only external plugins.
- `apps/cli/README.md:46`: shipped bundles resolve first from the dsh installation; profile `node_modules` is for out-of-tree plugins.
- `packages/boot/plugin-manager/src/official-install-target.ts:48-50`: missing built runtime in an official source bundle is a checkout preparation error, not runtime bootstrap work.
- `apps/desktop-host/src/index.ts:41-53` (TS oracle): the desktop host receives a prepared `runtimeDir`, resolves `node_modules/@deepseek-ai/dsh/package.json`, loads the profile, and calls `runProfile` in the host Node process.
- `apps/desktop-host/src/index.ts:55-64`: a package-manager command is explicitly passed only for plugin-manager operations; it is not the profile composition/boot path.
- `apps/cli/src/profile-boot.ts:1-10`: shared oracle profile boot stacks patch layers and mounts the tree in-process.
- `benchmarks/session-open/session-open.bench.ts:75-77`: oracle feature-level retained heap baseline 26.1 MiB after agent resume.
- `benchmarks/terminal-io/terminal-io.bench.ts:27`: oracle terminal retained budget 16 MiB.
- `benchmarks/conversation-fold/conversation-fold.bench.client.ts:69`: oracle streaming fold retained baseline 16 MiB.
- `benchmarks/session-corpus/session-corpus.bench.ts:68-74`: oracle extreme corpus peak RSS ceilings 742.7/1197.8/745.1 MiB; workload ceilings, not boot targets.

Therefore this lane's pass/fail is mechanical against the product mandate above, not a claim of oracle whole-app RSS parity. The oracle comparison that *is* mechanically meaningful is boot architecture: oracle distribution boots from prepared runtime packages; runtime npm materialization in the Rust clone has no oracle boot-path analogue.

## Candidate changes after fleet40 relevant to MEM-BASE defects

All four memory-related commits are ancestors of the exact candidate:

- `a6ec58c8840722c82817ba6f6a07eea63eb52d25` — Reduce compatibility worker residency
- `5a80c31ca484a0ad30a4983a3f5f910250d4acb1` — Reduce desktop host compatibility residency
- `c835821de4773c718df86e53f1a9a4a05b96f9fb` — Reduce attachment compatibility worker residency
- `afe3ff014ab16d30c137e44079589fcc8fbaed3a` — activate empty browser host entries natively

Mechanical source evidence at candidate:

- `rust/apps/dsh/src/runtime_boot.rs:1068-1069`: desktop-surface boots register `register_desktop_replaced_api_rows` and `register_desktop_replaced_client_rows` before activation.
- `rust/crates/boot/app-boot/src/units/u093a/desktop_plane.rs:17-43`: oracle Web/API controller rows already represented by the GPUI host's native command plane are explicitly replaced, including Typert/API controllers and browser client runner rows; lines 98-106 replace every `dsh-client-*` row for the GPUI surface because the shell does not load browser client modules.
- `rust/apps/dsh/src/runtime_boot.rs:1240-1241`: after composition, the host retires the stateless metadata worker and reports retained compatibility activations.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:225-249`: bridge exposes `retained_activations` and `retire_metadata_worker`.
- `rust/crates/cordis/src/js_bridge/node_worker.rs` metadata-worker implementation and tests (notably 5682-5751): `eval`/`inspect` are routed to a separate metadata worker so inactive-row module graphs do not remain pinned in the activation worker.
- `rust/crates/cordis/src/js_bridge/node_worker.rs` activation-worker residency logic: activation worker residency is explicitly keyed by live activation IDs.
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs` around `AttachmentLocalFactory` and `register_core_factories` (`attachment-local` registration at the candidate): attachment-local now activates natively instead of retaining the oracle JS module graph.

These changes directly target fleet40 MEM-BASE-1 / memory-attribution D2 (steady Node compatibility residency), so fleet40 conclusions must not be copied without runtime re-measurement. A mechanical count of `EXPLICIT_LEGACY_ADMISSIONS` in `rust/crates/boot/app-boot/src/units/u093a/inventory.rs` drops from **177** entries at fleet40 `b94d86436` to **134** at candidate `2675a9da` (`client-*` admissions from 67 to 24; API admissions remain 6), but admission rows for the desktop-replaced API plane still exist and can still feed payload collection.

## Residual first-boot npm/materialization risk visible statically

`rust/apps/dsh/src/assets/legacy-payload-materializer.mjs` at exact candidate still contains runtime dependency installation:

- lines 136-148: `ensureTypescript()` creates `.build-tools` and runs `npm install --omit=dev --ignore-scripts --no-audit --no-fund typescript@<spec>` when TypeScript is absent.
- lines 150-151: `ensureTypescript()` executes before the cached-payload fast path, so a fresh `DSH_HOME` always pays TypeScript installation whenever materialization is required.
- lines 386-392: external dependency closure is installed at runtime with one `npm install --omit=dev ...` inside the materialization temp tree.
- lines 420-449: TypeScript source is transpiled into the generated `node_modules` payload at boot.
- diff `b94d86436..2675a9da` for this file only changes report envelope sizing (lines 345-353 and 493-499); it does **not** remove npm/materialization from first boot.

Consequence: even if post-fleet40 native replacement eliminates steady-state Node residency, MEM-BASE-2 / memory-attribution D1 may remain residual whenever any admitted legacy row triggers materialization. This is not hypothetical at candidate: `rust/apps/dsh/src/runtime_boot.rs:492-516` collects payload entry names by explicit legacy admission from the composed tree (not by actual JS activation), and `runtime_boot.rs:1079-1088` materializes that collected list before activation. Desktop-replaced rows therefore still cause payload cost if their names remain admitted; in addition `legacy-payload-materializer.mjs:261-285` scans the installation-wide dependency closure. Runtime evidence decides how large the transient/disk payload is in this exact boot.

## Exact runtime-source pin

The shell's runtime discovery (`rust/crates/host/src/desktop_runtime.rs:48-75`) prefers `DSH_DESKTOP_RUNTIME_DIR`/`DSH_RUNTIME_DIR` and otherwise falls back through executable/cwd ancestors to compile-time source. To avoid mutable-parent contamination, runtime measurement sets:

`DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh41-integrated-build`

That directory is a clean git worktree exactly at `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`.
