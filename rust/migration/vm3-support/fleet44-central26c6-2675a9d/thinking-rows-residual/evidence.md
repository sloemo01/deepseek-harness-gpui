# fleet44 thinking/running rows residual validation

Lane: `thinking-rows-residual`  
Candidate: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (`devin/vm3-central6eebbc-ui-validation`, central26c6 integration)  
Oracle: TypeScript commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Prior baseline revalidated: fleet40 central `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (not copied blindly)

## Verdict

**FAIL — 9 residual defect families, 0 fully fixed, 0 stale, 0 new.** Pure reasoning/paragraph and elapsed-duration helpers still pass mechanically (5,911 paragraph cases, zero mismatches). central26c6 visibly improved some implementation pieces: Think rows now call `text_shimmer`, use chevron-up when expanded, and use delta-aware header metrics; running rows now call `text_shimmer`; closed footer numerics use shaped `tnum` runs; stopped/failed footer controls are suppressed. Those are partial changes, not parity fixes: production still drops the running bit before Think rendering, shimmer is an opacity pulse rather than the oracle sweep, stopped/failed process contents can still be folded away, pause/policy/generation semantics are absent, and the APNG whale still decodes as one frame in GPUI.

## Freshness

`binary-verification.json` was generated at `2026-11-29T05:24:09.951797+00:00` from `/Users/devin/dsh-fleet44-runtime/build-manifest.json`:

- manifest `candidate_commit` / `validation_head`: exact `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`
- manifest `built_at`: `2026-11-29T05:19:43.209565+00:00`
- `dsh`: sha256 and size match manifest; mtime `2026-11-29T05:19:42.987199+00:00`
- `dsh-gpui`: sha256 and size match manifest; mtime `2026-11-29T05:19:43.028807+00:00`

The runtime probe script is `run-runtime-probe.sh`. It serializes through `mkdir /tmp/dsh44-runtime-lock`, writes `lane=thinking-rows-residual` and its pid in `owner`, launches only the manifest `dsh-gpui`, captures timestamps/screenshots/logs, kills its process tree, removes only `/tmp/dsh44-thinking-rows-residual-*`, and releases only its own lock. Runtime outcome is summarized in `runtime/runtime-summary.json` when present.

**Runtime outcome:** blocked before launch. The final probe waited 180 seconds for `/tmp/dsh44-runtime-lock` and timed out at `2026-11-29T05:32:30Z` while other lanes continuously owned the lock (`stop-click-cancel-residual`, `settings-chat-effects-popovers`, then `choose-workspace-picker`). No foreign lock was stolen, no process was launched, and no screenshots are claimed. See `runtime/runtime-summary.json`.

## Mechanical pure-helper comparison

`mechanical_compare.py` compares transliterations of the exact cited TS/Rust pure helpers over deterministic and generated corpora. Result (`mechanical-pure-helper-results.json`):

- paragraph cases: **5,911**
- reasoning signature cases: **14**
- duration cases: **12**
- pure helper mismatches: **0**

This pass is narrow. It does not validate production integration, which is where the residual defects remain.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Result object: `result.json`.

| Check | Status | fleet40 classification | Key evidence |
|---|---:|---|---|
| Binary freshness | pass | new candidate verified | `binary-verification.json` |
| Pure reasoning text/summary helpers | pass | still passing | `mechanical-pure-helper-results.json` |
| Pure elapsed/footer decision helpers | pass | still passing | `mechanical-pure-helper-results.json` |
| Whale source asset bytes | pass | still passing | `apng-asset-comparison.json` |
| Closed footer numeric shaping | pass | improved | candidate `transcript.rs:917-964` |
| D1 streaming Think running-state propagation | **fail** | residual | candidate `transcript.rs:92-96,555-560,1629` |
| D2 Think shimmer/chrome/clipping/typography | **fail** | residual, partially changed | candidate `reasoning.rs:151-235`, `controls.rs:524-557` |
| D3 nested Think disclosure reset | **fail** | residual | candidate `main.rs:19597-19627,19865-19906` |
| D4 stopped/failed always-open invariant | **fail** | residual, partially changed | candidate `main.rs:19563-19627`, `transcript.rs:2036-2112` |
| D5 running shimmer/numerics/divider | **fail** | residual, partially changed | candidate `running.rs:72-102`, oracle `ChatView.module.css:218-279` |
| D6 disconnected/paused elapsed freeze | **fail** | residual | candidate `running.rs:45-65`, `main.rs:19160-19186,19641-19646` |
| D7 animated whale | **fail** | residual | `gpui-img-frames-excerpt.txt:634-689`, candidate `running.rs:28-39` |
| D8 presentation policy/generation state | **fail** | residual | candidate `main.rs:7119-7140,19563-19647,19865-19906` |
| D9 footer/shimmer micro-transitions | **fail** | residual | candidate `transcript.rs:2063-2110`, `controls.rs:524-557` |

## Exact defect reproductions

### D1 — streaming Think row state propagation (residual, major)

Oracle `ReasoningRow.tsx:49-67,86-102` accepts `running`, uses `latestCompletedParagraphFirstLine` while streaming, exposes `data-state=running`, and passes `running` into `DisclosureRow`. Candidate `Row::Reasoning` at `transcript.rs:92-96` still has only `seq/text/language`; browser projection at `transcript.rs:555-560` drops `row.status`; rendering at `transcript.rs:1629` calls `reasoning_row_model(text, false, open, true)`. Reproduce by streaming reasoning before first prose: the Think row can never enter running state.

### D2 — Think shimmer/chrome/clipping/typography (residual, partially changed, major)

Candidate improvement: `reasoning.rs:178-183,201-206` now invokes `text_shimmer`; `170-174` uses chevron-up when expanded; `157-167` uses delta-aware header metrics. Residual gaps: production active state is impossible because of D1; `controls.rs:524-557` implements a duplicate-text opacity animation, not the oracle opposed translated masks (`TextShimmer.module.css:34-77`); collapsed rows lack oracle hover chevron-down (`DisclosureRow.tsx:74-84`); streaming summaries retain ellipsis rather than fade/clip (`ReasoningRow.module.css:59-66`); expanded body metrics remain fixed at 13/20/22 (`reasoning.rs:222-230`).

### D3 — nested Think disclosure reset (residual, major)

Oracle `ChatNodeSeat.tsx:122-130` increments `disclosureReset` when process content hides/collapses. Candidate `main.rs:19597-19627` hides process rows but does not reset nested row state, while `main.rs:19865-19906` retains/reuses `reasoning:<seq>` in `process_open_rows`. Expand Think, fold its parent Turn, reopen the parent: the nested Think remains expanded in GPUI, unlike oracle reset semantics.

### D4 — stopped/failed always-open invariant (residual, partially changed, major)

Oracle `turn-process.ts:49-58` makes live/aborted/interrupted/error turns always open; `TurnProcessNodeView.tsx:19,45-59` disables collapse. Candidate now suppresses footer interaction for stopped/failed by comparing localized label strings (`transcript.rs:2046-2048`), but process rows are still filtered by the ordinary latest/manual fold test (`main.rs:19597-19627`) with no typed end-reason exception. An older stopped/failed turn is folded by default and cannot be reopened. Reproduce with two stopped/failed turns containing process rows.

### D5 — running shimmer, numeric stability, divider visibility (residual, partially changed, major)

Candidate `running.rs:100` now uses `text_shimmer`, but the primitive is opacity pulsing rather than the oracle sweep; no tabular numeric font feature is applied to the flattened running label; the divider is unconditionally drawn at `running.rs:82-90`. Oracle `ChatView.module.css:237-264` makes divider opacity conditional and `276-279` requires tabular numerals.

### D6 — elapsed freeze while disconnected/paused (residual, major)

Oracle `RunningStatus.tsx:10-32` accepts `paused` and skips clock updates; `ChatFlow.tsx:32-46,94-98` supplies disconnected/connecting as paused. Candidate `render_running_status*` has no paused parameter (`running.rs:45-65`), the clock ticks while `session_running` (`main.rs:19160-19186`), and row construction injects `Utc::now()` (`main.rs:19641-19646`). Disconnect during a turn: elapsed continues advancing.

### D7 — running whale animation (residual, major)

The Rust and oracle APNG assets remain byte-identical (`apng-asset-comparison.json`). Candidate still passes the PNG directly to `gpui::img` (`running.rs:31-39`). GPUI 0.2.2 expands frames only for GIF/WebP; PNG falls through to one decoded frame (`gpui-img-frames-excerpt.txt:634-689`). Observe any running turn for one cycle: the whale is static.

### D8 — collapse presentation policy and generation-aware open state (residual, major)

Oracle `presentation-policy.ts:7-23,25-86` defines verbose/no-fold, folded replies, collapse timing, grouping, live detail, and settled reasoning preview; `stores.ts:28-44` keys manual open state by turn plus answerStep generation; `ChatNodeSeat.tsx:61-117` derives always-open/interleaved/reply/member behavior. Candidate reads `transcriptView`, `collapseTiming`, and `foldedReplies` only to update settings rows (`main.rs:7119-7140,7244-7270`). The transcript filter/open state (`main.rs:19563-19647,19865-19906`) does not consume those preferences or answerStep generation.

### D9 — micro-transitions and primitive shimmer (residual, minor)

Oracle footer CSS transitions color and chevron rotation over 100ms (`TurnProcessNodeView.module.css:15-18,30-40,57-61`). Candidate swaps rotation/hover state immediately (`transcript.rs:2063-2110`). Oracle shimmer translates opposed sweep/highlight masks in 48 steps (`TextShimmer.module.css:34-77`); candidate `text_shimmer` overlays duplicate text and animates opacity (`controls.rs:524-557`).

## Artifact inventory

- `result.json`, `pass-fail-matrix.json` — machine-readable verdicts
- `candidate-source-excerpts.txt` — exact `git show 2675a9d:<path>` excerpts with line numbers
- `oracle-source-excerpts.txt`, `oracle-reasoning-css.txt`, `oracle-running-css.txt`, `oracle-turn-process-css.txt` — exact oracle excerpts
- `mechanical_compare.py`, `mechanical_compare.log`, `mechanical-pure-helper-results.json` — pure helper corpus
- `apng-asset-comparison.json`, `gpui-img-frames-excerpt.txt` — whale asset and decoder evidence
- `binary-verification.json`, `build-manifest.snapshot.json` — runtime freshness
- `run-runtime-probe.sh`, `ui-driver.swift`, `window-info.swift`, `runtime/` — serialized runtime attempt/evidence
- `commands.txt` — exact command forms used

No product source was edited; no branch was switched; no commit/push/PR was made. No binaries, node_modules, payload caches, target directories, or isolated-home state were copied into artifacts.
