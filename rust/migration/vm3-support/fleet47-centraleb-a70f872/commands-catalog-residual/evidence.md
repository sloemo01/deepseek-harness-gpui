# commands-catalog-residual validation evidence

Lane: `commands-catalog-residual`  
Exact candidate validated: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`  
Manifest integrated central baseline: `eb495ec39` (manifest `central_commit`); validation head/candidate exact full commit `a70f8725f89a66a9ba425bb05e98adaf4003fe28`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (clean)  
Rust static evidence: immutable `git show a70f8725f89a66a9ba425bb05e98adaf4003fe28:rust/...` blobs, not the mutable parent checkout (`57a22bc1c9747bb065bf72aa8a7435697f503641`).

## Verdict

**PASS — `commands/list` returns the exact six-command oracle catalog at exact candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28` and does not 404.**

A production-mode `/Users/devin/dsh-fleet47-runtime/dsh desktop-host` process was launched only after acquiring mkdir lock `/tmp/dsh47-runtime-lock`. The lane created a real session, POSTed the GPUI-shaped unary envelope to `/api/commands/list`, and received **HTTP 200 OK** at `2026-11-29T07:01:49.614538Z`. The decoded `result.value` exactly equals `oracle-catalog.expected.json`: ordering, `definitionId`, descriptions, input hints, optional-field omission, and attachment flags all match. Defect count: **0**.

## Freshness and serialization

- Manifest `candidate_commit` / `validation_head`: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`
- Manifest `central_commit`: `eb495ec39`
- Manifest/binary build time: `2026-11-29T06:54:46.166035+00:00`
- `dsh` sha256 `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0` exactly matches manifest; size `61322320`.
- `dsh-gpui` sha256 `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d` exactly matches manifest; size `59187744`. It was freshness-verified but not launched because this lane exercises the production desktop Host HTTP surface directly.
- Runtime source root `/Users/devin/dsh41-integrated-build` HEAD is exactly the candidate and `git status --porcelain` is empty.
- Runtime lock acquired `2026-11-29T07:01:47Z` by owner pid `42787`; launch `2026-11-29T07:01:47.109257Z`; ready `2026-11-29T07:01:49.567817Z`; request `2026-11-29T07:01:49.614181Z`; response `2026-11-29T07:01:49.614538Z`; controlled shutdown rc `0`; lock released `2026-11-29T07:01:49Z`.
- Screenshot time: not applicable; this is an HTTP/Remote transport lane rather than a GUI pixel lane. The machine-readable unary response is the required evidence.
- Temporary `/tmp/dsh47-commands-catalog-*` state was removed; no binaries, payload caches, target dirs, node_modules, or large runtime state were copied.

## Exact runtime catalog

1. `compact` — `@deepseek-ai/dsh-command-compact`; Compact older conversation history; no input
2. `export` — `@deepseek-ai/dsh-session-log-export`; Download this Session log as a ZIP archive; no input
3. `feedback` — `@deepseek-ai/dsh-command-feedback`; Record feedback about this session; input hint `<text>`
4. `goal` — `@deepseek-ai/dsh-command-goal`; Set or view the goal for a long-running task; input hint `[<objective>|clear|edit <objective>|pause|resume]`; attachments true
5. `permission` — `@deepseek-ai/dsh-permission-presets`; Switch the permission preset (sandbox mode + approval policy); input hint `<preset>`
6. `plan` — `@deepseek-ai/dsh-plan-mode`; Enter or leave plan mode; input hint `[off|message]`; attachments true

Observed runtime order: `compact, export, feedback, goal, permission, plan`. `input` is absent for `compact` and `export`; `attachments: true` appears only for `goal` and `plan`.

## Oracle file/line authority

- `compact`: `packages/compaction/command-compact/src/index.ts` lines 3, 104-105
- `export`: `packages/session-query/session-log-export/src/index.ts` lines 82-84
- `feedback`: `packages/feedback/command-feedback/src/index.ts` lines 8, 122-123
- `goal`: `packages/goal/command-goal/src/index.ts` lines 3, 195-196
- `permission`: `packages/interaction/permission-presets/src/index.ts` lines 264-266
- `plan`: `packages/plan/plan-mode/src/index.ts` lines 22, 252-253
- ordering/projection: `packages/interaction/commands/src/index.ts` lines 218, 315, 319

Machine-readable check detail is in `static-analysis.json`; numbered excerpts are in `oracle-source-excerpts.txt`.

## Candidate exact-commit file/line authority

- implementation registration: `rust/apps/web/src/backend.rs` lines 5659, 5662, 5669
- oracle catalog literals: `rust/apps/web/src/command_handlers.rs` lines 763, 769, 777, 785, 793, 804, 812
- runtime name sort: `rust/crates/interaction/commands/src/units/u007c/runtime.rs` lines 684, 691
- optional wire shape: `rust/crates/interaction/commands/src/units/u007c/types.rs` lines 141, 178-179
- desktop route inventory/no-404 path: `rust/apps/dsh/src/desktop_remote.rs` lines 710, 734, 739, 744; router fallback `rust/crates/host/src/rpc.rs` lines 224, 227
- GPUI caller: `rust/apps/dsh-gpui/src/main.rs` line 12418

Machine-readable check detail is in `static-analysis.json`; numbered excerpts are in `candidate-source-excerpts.txt`.

## fleet45 overlap / wave26-central eb495ec3 revalidation

fleet45's lane result was already PASS at `94dca89161d346718661593dcac0d0b06be36273`; the older missing-route/404 defect was classified fixed there. This lane did **not** copy that conclusion blindly. At exact candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28`:

- `command_handlers.rs`, command runtime ordering, wire types, host RPC fallback, and GPUI Remote client blobs are byte-identical to fleet45.
- `backend.rs` and `desktop_remote.rs` changed overall after fleet45, primarily around plugin inventory/manager integration, but the local `commands/list` dispatcher-registration region is byte-identical (`fleet45-relevant-region-comparison.json`) and the 50-line dispatcher-inventory routing region from `let dispatcher_unary_endpoints` is byte-identical (`desktop-inventory-region-comparison.json`).
- The 80-line GPUI `commands/list` caller neighborhood is byte-identical (`gpui-commands-list-snippet-diff.txt`).
- Most importantly, the fresh exact-candidate runtime independently returned HTTP 200 with exact catalog equality.

Classification: **fixed, not residual**; no changed or new defect observed in this lane.

## Files

- `result.json` — machine-readable verdict and references
- `pass-fail-matrix.json` — exact pass matrix
- `oracle-catalog.expected.json` — expected canonical six-row array
- `commands-list-response.json` / `commands-list-comparison.json` — runtime response and exact comparison
- `runtime-evidence.jsonl`, `runtime-summary.json`, `host.stderr.log`, `lock.log` — launch/control/HTTP evidence
- `static-analysis.json`, oracle/candidate excerpts, fleet45 blob/region comparisons — exact-source static proof
- `commands.log` — exact commands and launch shape

Generated final report at `2026-11-29T07:03:15.271743Z`.
