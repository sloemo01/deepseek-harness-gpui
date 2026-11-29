# fleet58 workspace-relaunch-autoselect evidence

Lane: `workspace-relaunch-autoselect`
Exact central candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b`
Immediate baseline: fleet57 central `4265dcaee0524760e053106a80a1dab890e3831f`
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
Verdict: **fail**. Fresh exact-binary runtime re-proves the oracle-shaped persisted selection is still ignored on relaunch; exact-source comparison re-proves no production selection persistence seam exists. Visible hydration of the seeded persisted user message remains **fixed/passing** when the correct nonblank row is manually selected.

The fleet57 artifacts were used only as the immediate baseline and harness template. Every runtime fact below was re-measured at exact central `725e33f29b3c3e336fa9aade145c7de68d95701b`; every static fact was re-extracted with `git show` at that exact commit and cross-checked against the read-only exact checkout `/Users/devin/dsh-central-baea` (HEAD verified as the same commit).

## Runtime freshness and serialization

Runtime manifest: `/Users/devin/dsh-fleet58-runtime/build-manifest.json`

- manifest `candidate_commit`: `725e33f29b3c3e336fa9aade145c7de68d95701b` (exact match)
- manifest `built_at`: `2026-11-29T14:26:27.184922+00:00`
- `/Users/devin/dsh-fleet58-runtime/dsh`: sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, size 62,089,632, exact manifest match
- `/Users/devin/dsh-fleet58-runtime/dsh-gpui`: sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, size 60,798,768, exact manifest match

Full verification: `binary-verification.txt`.

The measurement driver acquired `/tmp/dsh58-runtime-lock` at `2026-11-29T14:33:01.811204Z` (writing lane/pid ownership), after waiting fairly while other lanes held it; it never removed or stole another lane's lock. It finished at `2026-11-29T14:33:55.586522Z`, killed its process trees, removed `/tmp/dsh58-workspace-relaunch-rpc-runtime` (`runtime_state_removed=true`), and released the lock, which a different lane then acquired normally.

Runtime timestamps:

- round1 launch / backend Ready: `2026-11-29T14:33:24.367921Z` / `2026-11-29T14:33:26.416672Z`
- round2 launch / backend Ready: `2026-11-29T14:33:33.034649Z` / `2026-11-29T14:33:34.997379Z`
- round2 seeded screenshots: `14:33:36.749209Z` (+1.75s after Ready) and `14:33:44.038212Z` (+9.04s)
- round2 manual-row click screenshot: `14:33:52.069408Z`

Primary runtime artifacts: `runtime-rpc-summary.json`, `runtime-observations.json`, `logs/runtime-rpc-actions.jsonl`, `logs/*-rpc-state.json`, driver source `relaunch_runtime_rpc.py`.

## Deterministic runtime reproduction

`relaunch_runtime_rpc.py` uses only the manifest-described binaries and the exact read-only candidate checkout `/Users/devin/dsh-central-baea` as the install anchor. It seeds workspace + session `session-0af9a1d3-0388-4930-8894-6cda7e497c04` titled `fleet58 relaunch probe row` with prompt `fleet58 relaunch hydration probe alpha` through `workspace/create`, `session/create`, `session/rename`, `session/prompt` (accepted), verifies the durable zstd log (16 event lines, sha256 `9181fdfbc4bca73fe7182a5c61fd2400285caef7e4bf4f3c26342e415772b061`, `contains_probe=true`), runs round1 unseeded, then seeds the exact oracle-shaped selection and runs round2.

### Round1: no saved selection, correct nonblank-row click

The driver clicked the correct target row at window-relative coordinate `(0.105,0.458)`. `screenshots/12-round1-manual-nonblank-hydration.png` (sha256 `1dbf333458e69ab6...`) visibly shows the correct target session hydrated. Immediately before quit, `$DSH_DESKTOP_INSTANCE_DIR/client-local-storage.json` still did **not** exist (`round1_selection_before_quit.exists=false`). The oracle's `replaceMain` selection write is synchronous, so this correct-click check is direct runtime corroboration; exact production-source absence of any writer is decisive proof.

One blank session `session-cdacb498-d1ab-4614-8266-9955a5f0a7e9` was created in round1 — oracle-conformant workspace fallback because a workspace target existed.

### Round2: exact oracle-shaped saved selection seeded

Before round2 the probe wrote exactly `{"dsh.sessions.current":"{\"sessionId\":\"session-0af9a1d3-0388-4930-8894-6cda7e497c04\"}"}` to the isolated instance's `client-local-storage.json`; `round2_selection_before_click` confirms it existed and parsed to the target session.

Screenshots `14-round2-seeded-early.png` and `15-round2-seeded-settled.png` are byte-identical (sha256 `30d64fe5d32950ed...`, +1.75s and +9.04s after backend Ready): both keep the hero `New Session` composer for `workspace-target` active while the saved nonblank row `fleet58 relaunch probe row` remains visible but unselected in the sidebar. Thus the exact oracle selection payload is still ignored; the saved nonblank session is not auto-selected on relaunch. Round2 created no additional blank: the round1 blank was reused (partial non-defect carried forward).

### Manual nonblank-row selection and visible hydration: fixed/passing again

`screenshots/16-round2-manual-nonblank-hydration.png` is byte-identical to round1 screenshot 12 (sha256 `1dbf333458e69ab6...`) and visibly contains the correct session chrome (`fleet58 relaunch probe row`, `Standard mode`, Chat/Trajectory tabs, docked composer) plus the persisted user bubble `fleet58 relaunch hydration probe alpha` and a `Failed` row. The fleet54 empty-transcript defect still does not reproduce at this exact candidate.

## Exact-source static comparison

Machine-readable output: `static-analysis.json`; scan evidence: `candidate-grep-evidence.txt`; excerpts: `candidate-main-excerpts.txt`, `candidate-navigation-excerpts.txt`, `oracle-navigation-excerpt.txt`, `oracle-conversation-excerpt.txt`.

### Mechanical fleet57-to-fleet58 comparison

- `rust/crates/client/ui-core/src/workspace/navigation.rs`: byte-identical (sha256 `7a153f3e...`)
- `rust/apps/dsh-gpui/src/terminal.rs`: byte-identical (sha256 `dea1cb83...`)
- `rust/apps/dsh-gpui/src/main.rs`: changed (`b257e3df...` -> `228f3b1f...`), touched by two of the 13 range commits: `861c7eb2a` (incremental streaming transcript updates) and `725e33f29` (WebKit Browser sidebar)
- **Lane-relevant regions byte-identical despite the whole-file change**: `select_workspace_session` (manual row selection), the startup readiness/default/recent/create block, and the `active_session_blank` forced-blank region are each byte-identical between candidates (diff-verified, see `candidate-grep-evidence.txt`). The `861c7eb2a` change inside `install_session_runtime` affects only steady-state incremental updates (`update_since`/`apply_window_update`), not selection persistence or initial snapshot hydration.
- None of the other 11 post-fleet57 commits (live profile model turns, standalone Web permission plane, pending approvals, worker tool metadata, idle redraws, workspace-change Web turns, changed-file cards, Think disclosure, DeepSeek auth readiness, oracle tool ordering) touch the lane-relevant navigation/persistence seam.

### Oracle contract (unchanged since fleet57; same oracle checkout)

- `packages/client/ui-workspace/src/client/navigation.ts:175-176` — `MainSelection` persisted as `dsh.sessions.current`
- `navigation.ts:440-461` — startup watcher and transient-failure retry through `waiting`
- `navigation.ts:474-503` — `restoreSelection`: direct-parent subagent first, saved nonblank directly, saved blank only with affinity, then workspace fallback, with `beginNavigation()` cancellation
- `navigation.ts:533-554` — `replaceMain` retains the target with conversation facet and writes selection
- `packages/client/store/src/index.ts:146-162` — localStorage whole-value JSON contract

### Candidate implementation gaps (re-verified at exact candidate)

- exact production scan found **no Rust match** for `dsh.sessions.current` or `client-local-storage` under `rust/apps` or `rust/crates` (matches in `rust/migration/ts2rust/*.json` are oracle IR copies, not production code)
- `FileKeyValueStorage` instantiated only as terminal-only `terminal-client.json` at `main.rs:21575-21577`
- `MainSelection`/`restoration_plan` confined to `rust/crates/client/ui-core/src/workspace/navigation.rs` with no shipped GPUI caller
- startup `main.rs:21586-21648` never reads persisted selection
- manual row selection `main.rs:11997-12020` writes no selection
- forced blank `main.rs:1853-1862` unchanged

## Defect classification

`pass-fail-matrix.json` is the machine-readable matrix. Counted defects: **10** (same shape as fleet57; WRA58-D1..D11 with D3 passing and O1 informational).

- **Residual critical:** no write of `dsh.sessions.current` (D1); no read/startup consumption of exact oracle-shaped selection (D2) — both runtime re-proven at exact candidate
- **Fixed/passing:** visible hydration of the persisted nonblank session user message after correct manual row selection (D3) — runtime re-proven at exact candidate
- **Residual static:** forced blankness during workspace-hint loading (D4), missing navigation cancellation (D5), subagent restore (D6), ungrouped-history creation (D7), transient retry (D8), blank affinity (D9), declined-blank projection refresh (D10), default-failure recovery (D11)
- **Changed/partial non-defect:** blank reuse still occurs (O1); round2 reused the round1 blank
- **New lane-relevant defects in the post-fleet57 range:** none identified — the 13 range commits do not regress or fix the seam; lane-relevant regions are byte-identical

## Artifact and process notes

- No product source edited; no commits/pushes/PRs; no branch switches in the parent checkout.
- No cargo builds, dependency installs, broad suites, or extra worktrees.
- Runtime temp state `/tmp/dsh58-workspace-relaunch-rpc-runtime` removed; `/tmp/dsh58-main.rs`, `/tmp/dsh58-nav.rs`, `/tmp/main-*.rs` static scratch files cleaned up separately.
- No binaries, node_modules, payload caches, target dirs, or large runtime state copied here. Artifacts are screenshots, logs, JSON, small excerpts, and the validation driver.
