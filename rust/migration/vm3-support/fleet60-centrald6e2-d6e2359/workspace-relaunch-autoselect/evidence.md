# fleet60 workspace-relaunch-autoselect evidence

Lane: `workspace-relaunch-autoselect`
Exact central candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
Immediate prior complete baseline: fleet58 central `725e33f29b3c3e336fa9aade145c7de68d95701b` (fleet59 was incomplete and not used as proof)
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
Verdict: **fail**. Fresh exact-hash runtime re-proves that the oracle-shaped persisted selection is still ignored on relaunch and that correct manual row selection writes no selection file. Exact-source comparison re-proves that no production selection persistence seam exists. Visible hydration of the seeded persisted user message remains **fixed/passing** when the correct nonblank row is manually selected.

Fleet58 artifacts were used only as the prior baseline and harness template. Every runtime fact below was re-measured at candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`; every static fact was re-extracted with `git show`/exact-commit scans. The read-only central install anchor `/Users/devin/dsh-central-baea` was verified at the exact candidate (`repo-state.txt`).

## Runtime freshness and serialization

Runtime manifest: `/Users/devin/dsh-fleet60-runtime/build-manifest.json`

- manifest `candidate_commit`: `d6e23593aa48c69ef4e823a842eaddb61d2ad200` (exact match)
- manifest `built_at`: `2026-11-29T15:20:18.665153+00:00`
- launched `/tmp/dshcentralrel-target/release/dsh`: sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, size `62089168`, exact manifest match
- launched `/tmp/dshcentralrel-target/release/dsh-gpui`: sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, size `60899936`, exact manifest match
- canonical copies `/Users/devin/dsh-fleet60-runtime/dsh` and `dsh-gpui` were independently cross-checked byte-identical by sha256; their mtimes match the manifest copy time. The launched target-release artifacts are under the manifest's own `target_dir` and have the same exact hashes. Full details: `binary-verification.txt`.

The measurement driver acquired `/tmp/dsh60-runtime-lock` at `2026-11-29T15:22:36.397306Z` after waiting fairly while another lane held it, wrote lane/pid ownership, never stole or removed another lane's lock, and released it at `2026-11-29T15:23:32.745704Z` only after both GUI process trees had exited. It removed `/tmp/dsh60-workspace-relaunch-rpc-runtime` (`runtime_state_removed=true`).

Runtime timestamps:

- binary verification: `2026-11-29T15:21:53Z`
- round1 launch / backend Ready: `2026-11-29T15:22:58.021524Z` / `2026-11-29T15:22:59.956472Z`
- round2 launch / backend Ready: `2026-11-29T15:23:08.128240Z` / `2026-11-29T15:23:10.178099Z`
- round2 seeded screenshots: `2026-11-29T15:23:10.773072Z`, `2026-11-29T15:23:12.319365Z`, `2026-11-29T15:23:19.615040Z`
- round2 manual-row screenshot: `2026-11-29T15:23:27.707441Z`

Primary runtime artifacts: `runtime-rpc-summary.json`, `runtime-observations.json`, `logs/runtime-rpc-actions.jsonl`, `logs/*-rpc-state.json`, screenshots, driver source `relaunch_runtime_rpc.py`.

## Deterministic runtime reproduction

`relaunch_runtime_rpc.py` uses exact-hash binaries and the exact read-only candidate checkout `/Users/devin/dsh-central-baea` as install anchor. It seeds workspace `workspace-target` plus session `session-58f0215c-d38a-42dc-aec0-070e784c3771` titled `fleet60 relaunch probe row` with prompt `fleet60 relaunch hydration probe alpha` through `workspace/create`, `session/create`, `session/rename`, and accepted `session/prompt`; verifies the durable zstd log; runs round1 unseeded; seeds the exact oracle-shaped selection; then runs round2.

Seed evidence: durable target log size `16` event lines, sha256 `f0a3d22d3f405c9a2771f0932b9d28022d6b1e4642027393927cbb5048a200f1`, `contains_probe=true`.

### Round1: no saved selection, correct nonblank-row click

The driver clicked the correct target row at window-relative coordinate `(0.105,0.458)`. `screenshots/12-round1-manual-nonblank-hydration.png` (sha256 `81e70eb31fbb668b39116b7ff451094d37808ae8409dbc38cf06853ca9883363`) visibly shows the correct target session hydrated. Immediately before quit, `$DSH_DESKTOP_INSTANCE_DIR/client-local-storage.json` still did **not** exist (`round1_selection_before_quit.exists=false`). The oracle's `replaceMain` selection write is synchronous, so this correct-click check is direct runtime corroboration; exact production-source absence of any writer is decisive proof.

One blank session `session-6fd0b74a-7167-44a5-a792-a3540df91d88` was created in round1 — oracle-conformant workspace fallback because a workspace target existed.

### Round2: exact oracle-shaped saved selection seeded

Before round2 the probe wrote exactly `{"dsh.sessions.current":"{\"sessionId\":\"session-58f0215c-d38a-42dc-aec0-070e784c3771\"}"}` to the isolated instance's `client-local-storage.json`; `round2_selection_before_click` confirms it existed and parsed to the target session.

Screenshots `13-round2-seeded-at-ready.png`, `14-round2-seeded-early.png`, and `15-round2-seeded-settled.png` are byte-identical (sha256 `a5020bab2bf87437a81278166cf1650f99bc128c77b33d78d19e548553d05556`), captured about +0.6s, +2.1s, and +9.4s after backend Ready. The settled screenshot visibly keeps the hero `New Session` composer active for `workspace-target` while the saved nonblank row `fleet60 relaunch probe row` remains visible but unselected in the sidebar. Thus the exact oracle selection payload is still ignored; the saved nonblank session is not auto-selected on relaunch. Round2 created no additional blank: the round1 blank was reused (partial non-defect carried forward).

### Manual nonblank-row selection and visible hydration: fixed/passing again

`screenshots/16-round2-manual-nonblank-hydration.png` is byte-identical to round1 screenshot 12 (sha256 `81e70eb31fbb668b39116b7ff451094d37808ae8409dbc38cf06853ca9883363`) and visibly contains the correct session chrome (`fleet60 relaunch probe row`, `Standard mode`, Chat/Trajectory tabs, docked composer), the persisted user bubble `fleet60 relaunch hydration probe alpha`, and a `Failed` row. The fleet54 empty-transcript defect still does not reproduce at this exact candidate.

## Exact-source static comparison

Machine-readable output: `static-analysis.json`; scan evidence: `candidate-grep-evidence.txt`; excerpts: `candidate-main-excerpts.txt`, `candidate-navigation-excerpt.txt`, `oracle-excerpts.txt`; collector: `collect_static.py`.

### Mechanical fleet58-to-fleet60 comparison

- `rust/crates/client/ui-core/src/workspace/navigation.rs`: byte-identical (sha256 `7a153f3ea6ade26f255565e68d603f2c0cc4d8ddec0cf71ada4e772050f923e5`)
- `rust/apps/dsh-gpui/src/terminal.rs`: byte-identical (sha256 `dea1cb83d37f235093abff2e9ba5fff89ed9e959ffd0d1a3fdf4d6ec1806e9ba`)
- `rust/apps/dsh-gpui/src/main.rs`: changed (`228f3b1f...` -> `68d31bb4...`), touched in the lane file set only by `2157b8122 Scope native Browser storage to its workspace` and `bb963a812 Match responsive Appearance cards to the oracle`
- **Lane-relevant regions byte-identical despite the whole-file change**: `select_workspace_session` (manual row selection), the forced `active_session_blank` region, the startup readiness/default/recent/create block, and `connect_workspace_session` are each byte-identical between fleet58 and exact candidate d6e23593 (hashes in `static-analysis.json`).
- The other ten post-fleet58 commits (permission/runtime context, provider models, terminal ownership/settings tests, oversized-body assertion, time-context reminder, Account indicator, workspace review controls/preview sizing, login-shell ordering, docs) do not touch the lane-relevant navigation/persistence seam.

### Oracle contract (unchanged; same oracle checkout)

- `packages/client/ui-workspace/src/client/navigation.ts:175-176` — `MainSelection` persisted as `dsh.sessions.current`
- `navigation.ts:440-461` — startup watcher and transient-failure retry through `waiting`
- `navigation.ts:474-503` — `restoreSelection`: direct-parent subagent first, saved nonblank directly, saved blank only with affinity, then workspace fallback, with `beginNavigation()` cancellation
- `navigation.ts:533-554` — `replaceMain` retains the target with conversation facet and writes selection
- `packages/client/store/src/index.ts:146-162` — localStorage whole-value JSON contract
- `packages/client/ui-conversation/src/client/skeleton/ConversationMainPanel.tsx:23-35` — loading nonblank session settles rather than flashing hero
- `packages/client/ui-workspace/tests/workspaces-service.client.spec.ts:359-364` — startup history requires explicit selection; oracle creates nothing

### Candidate implementation gaps (re-verified at exact candidate)

- exact production scan found **no Rust match** for `dsh.sessions.current` or `client-local-storage` under `rust/apps` or `rust/crates` (matches in migration IR, if any, are not production code)
- `FileKeyValueStorage` instantiated in shipped startup only as terminal-only `terminal-client.json` at `main.rs:21625-21628`
- `MainSelection`/`restoration_plan` confined to `rust/crates/client/ui-core/src/workspace/navigation.rs` with no shipped GPUI caller
- startup `main.rs:21635-21696` never reads persisted selection
- manual row selection `main.rs:12016-12038` writes no selection
- forced blank `main.rs:1853-1861` unchanged
- `connect_workspace_session` `main.rs:2317-2369` unchanged

## Defect classification

`pass-fail-matrix.json` is the machine-readable matrix. Counted defects: **10** (WRA60-D1..D11 with D3 passing and O1 informational).

- **Residual critical:** no write of `dsh.sessions.current` (D1); no read/startup consumption of exact oracle-shaped selection (D2) — both runtime re-proven at exact candidate
- **Fixed/passing:** visible hydration of the persisted nonblank session user message after correct manual row selection (D3) — runtime re-proven at exact candidate
- **Residual static:** forced blankness during workspace-hint loading (D4), missing navigation cancellation (D5), subagent restore (D6), ungrouped-history creation (D7), transient retry (D8), blank affinity (D9), declined-blank projection refresh (D10), default-failure recovery (D11)
- **Changed/partial non-defect:** blank reuse still occurs (O1); round2 reused the round1 blank
- **New lane-relevant defects in the post-fleet58 range:** none identified — the lane-relevant regions are byte-identical, and the only lane-file touches are Browser workspace storage scoping and Appearance card sizing

## Artifact and process notes

- No product source edited; no commits/pushes/PRs; no branch switches in the parent checkout.
- No cargo builds, dependency installs, broad suites, or extra worktrees.
- Runtime temp state `/tmp/dsh60-workspace-relaunch-rpc-runtime` removed. Static scratch script `/tmp/fleet60-wra-write-results.py` removed.
- No binaries, node_modules, payload caches, target dirs, or large runtime state copied here. Artifacts are screenshots, logs, JSON, small excerpts, and validation drivers.

Evidence compiled at `2026-11-29T15:26:55.992675Z`.
