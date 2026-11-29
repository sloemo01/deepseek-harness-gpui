# commands-catalog-residual validation evidence

Lane: `commands-catalog-residual`  
Exact candidate validated: `94dca89161d346718661593dcac0d0b06be36273`  
Integrated central baseline named by the manifest: `028c2cb85`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Rust static evidence: immutable `git show 94dca89161d346718661593dcac0d0b06be36273:...` blobs, not the mutable parent checkout (`57a22bc1c9747bb065bf72aa8a7435697f503641`).

## Verdict

**PASS — `commands/list` returns the exact six-command oracle catalog at the exact candidate and does not 404.**

A production-mode `/Users/devin/dsh-fleet45-runtime/dsh desktop-host` process was launched under `/tmp/dsh45-runtime-lock`. The lane created a real session, POSTed the GPUI-shaped unary envelope to `/api/commands/list`, and received **HTTP 200 OK** at `2026-11-29T06:09:29.985408Z`. The decoded `result.value` exactly equals `oracle-catalog.expected.json`: ordering, `definitionId`, descriptions, input hints, optional-field omission, and attachment flags all match. Defect count: **0**.

## Freshness and serialization

- Manifest `candidate_commit` / `validation_head`: `94dca89161d346718661593dcac0d0b06be36273`
- Manifest `built_at`: `2026-11-29T06:01:22.763363+00:00`
- `dsh` sha256 `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e` exactly matches manifest; size `59586688`.
- `dsh-gpui` sha256 also matched manifest; see `binary-verification.json`.
- Runtime source root `/Users/devin/dsh41-integrated-build` HEAD is exactly the candidate and `git status --porcelain` is empty.
- Runtime lock acquired `2026-11-29T06:09:26Z`; launch `2026-11-29T06:09:26.224797Z`; ready `2026-11-29T06:09:29.974043Z`; request `2026-11-29T06:09:29.985018Z`; response `2026-11-29T06:09:29.985408Z`; controlled shutdown rc `0`; lock released `2026-11-29T06:09:30Z`.
- Screenshot time: not applicable; this is an HTTP/Remote transport lane rather than a GUI pixel lane.
- Temporary `/tmp/dsh45-commands-catalog-*` state was removed; no binaries, payload caches, target dirs, node_modules, or large runtime state were copied.

## Exact runtime catalog

1. `compact` — `@deepseek-ai/dsh-command-compact`; Compact older conversation history; no input
2. `export` — `@deepseek-ai/dsh-session-log-export`; Download this Session log as a ZIP archive; no input
3. `feedback` — `@deepseek-ai/dsh-command-feedback`; Record feedback about this session; input hint `<text>`
4. `goal` — `@deepseek-ai/dsh-command-goal`; Set or view the goal for a long-running task; input hint `[<objective>|clear|edit <objective>|pause|resume]`; attachments true
5. `permission` — `@deepseek-ai/dsh-permission-presets`; Switch the permission preset (sandbox mode + approval policy); input hint `<preset>`
6. `plan` — `@deepseek-ai/dsh-plan-mode`; Enter or leave plan mode; input hint `[off|message]`; attachments true

Observed runtime order: `compact, export, feedback, goal, permission, plan`. `input` is absent for `compact` and `export`; `attachments: true` appears only for `goal` and `plan`.

## Oracle and candidate authority

Oracle file/line evidence is machine-recorded in `static-analysis.json` and excerpts are in `oracle-source-excerpts.txt`:

- `compact`: `packages/compaction/command-compact/src/index.ts` lines 3, 104-105
- `export`: `packages/session-query/session-log-export/src/index.ts` lines 82-84
- `feedback`: `packages/feedback/command-feedback/src/index.ts` lines 8, 122-123
- `goal`: `packages/goal/command-goal/src/index.ts` lines 3, 195-196
- `permission`: `packages/interaction/permission-presets/src/index.ts` lines 264-266
- `plan`: `packages/plan/plan-mode/src/index.ts` lines 22, 252-253
- ordering/projection: `packages/interaction/commands/src/index.ts` lines 218, 315, 319

Candidate exact-commit evidence is in `candidate-source-excerpts.txt` and `static-analysis.json`:

- implementation registration: `rust/apps/web/src/backend.rs` lines 5405-5415
- oracle catalog literals: `rust/apps/web/src/command_handlers.rs` lines 763-812
- runtime name sort: `rust/crates/interaction/commands/src/units/u007c/runtime.rs` lines 684-691
- optional wire shape: `rust/crates/interaction/commands/src/units/u007c/types.rs` lines 141, 178-179
- desktop route inventory/no-404 path: `rust/apps/dsh/src/desktop_remote.rs` lines 689, 713, 718, 723 and `rust/crates/host/src/rpc.rs` lines 224-227
- GPUI caller: `rust/apps/dsh-gpui/src/main.rs` line 12142

## fleet44 overlap classification

fleet44's lane result was already PASS at `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`; the older fleet40 missing-route/404 defect was classified fixed there. This lane did **not** copy that conclusion blindly. At the exact fleet45 candidate, all relevant backend/catalog/router/runtime/types/host/remote blobs are byte-identical to fleet44 (`fleet44-relevant-blob-comparison.json`); `apps/dsh-gpui/src/main.rs` changed elsewhere, but the 80-line `commands/list` caller neighborhood is byte-identical (`gpui-commands-list-snippet-diff.txt`). Static mechanical checks all pass, and the fresh fleet45 runtime independently returned HTTP 200 with exact catalog equality. Classification: **fixed**, not residual; no changed or new defect observed in this lane.

## Files

- `result.json` — machine-readable verdict and references
- `pass-fail-matrix.json` — exact pass matrix
- `oracle-catalog.expected.json` — expected canonical six-row array
- `commands-list-response.json` / `commands-list-comparison.json` — runtime response and exact comparison
- `runtime-evidence.jsonl`, `runtime-summary.json`, `host.stderr.log`, `lock.log` — launch/control/HTTP evidence
- `static-analysis.json`, oracle/candidate excerpts, blob comparison — exact-source static proof
- `commands.log` — exact commands and launch shape
