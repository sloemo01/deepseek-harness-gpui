# fleet50 thinking-rows-residual evidence

- Lane: `thinking-rows-residual`
- Candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (verified as a commit object)
- Oracle checkout HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Validation start: `2026-11-29T08:40:02Z`; matrix generated: `2026-11-29T08:47:20Z`
- Static authority: exact candidate source loaded through `git show 2af33fae...:<path>`; never the mutable parent checkout.
- Runtime authority: `/Users/devin/dsh-fleet50-runtime/build-manifest.json` was absent at both probes (`08:40:02Z`, `08:45:57Z`). Runtime is blocked; no old fleet binary was substituted, `/tmp/dsh50-runtime-lock` was not acquired, no GUI process launched, and no screenshots were produced.

## Bottom line

**Fail statically; runtime blocked.** All nine fleet45/fleet48 behavioral defects remain residual at exact candidate `2af33fae`. The candidate's production flat pipeline, process interaction, and chat-preference settings sections are byte-exact with fleet48. The reasoning/running renderers changed, but the change removed shimmer call sites rather than implementing the oracle shimmer, so D2/D5/D9 have a changed manifestation and remain failures.

Pure reasoning paragraph/signature handling and closed-turn elapsed formatting still pass mechanical comparison: 5,911 paragraph cases, 14 signature cases, 12 duration cases, and the footer decision matrix with zero mismatches (`mechanical-pure-helper-results.json`).

## Pass/fail matrix summary

| ID | Result | fleet45 overlap | Surface | Evidence |
|---|---:|---|---|---|
| P1 | pass | still passing | reasoning paragraph/signature pure helpers | `mechanical-pure-helper-results.json`, zero mismatches |
| P2 | pass | still passing | closed-turn elapsed/footer decisions | `mechanical-pure-helper-results.json`; `transcript.rs:916-963` |
| P3 | pass | still passing | whale source asset identity | `apng-asset-comparison.json` |
| P4 | pass | still passing | closed footer numeric `tnum` shaping | `transcript.rs:916-963` |
| D1 | fail | residual | streaming Think row state propagation | `transcript.rs:91-95,542-560,1618-1639,1926-1932` |
| D2 | fail | residual, changed manifestation | Think shimmer/disclosure/streaming clipping/typography | `reasoning.rs:140-238`; oracle `ReasoningRow.tsx`, `DisclosureRow.tsx`, shimmer CSS |
| D3 | fail | residual | nested Think reset when parent Turn folds | `main.rs:19568-19593,19831-19872`; oracle `ChatNodeSeat.tsx:122-130` |
| D4 | fail | residual | stopped/failed Turn always-open invariant | `main.rs:19538-19593`; `transcript.rs:2035-2110`; oracle `turn-process.ts:49-58` |
| D5 | fail | residual, changed manifestation | running shimmer/tabular numerals/divider | `running.rs:42-91`; oracle `RunningStatus.tsx:41-45`, `ChatView.module.css:237-279` |
| D6 | fail | residual | disconnected/paused elapsed freeze | `running.rs:42-55`; `main.rs:19128-19155,19607-19613`; oracle `ChatFlow.tsx:94-98` |
| D7 | fail | residual | whale APNG animation | `running.rs:28-39`; `gpui-img-frames-excerpt.txt` |
| D8 | fail | residual | presentation policy/generation-aware fold state | `main.rs:7547-7568,7656-7683,19529-19618,19831-19872`; oracle `presentation-policy.ts` |
| D9 | fail | residual, changed manifestation | footer micro-transition and shimmer primitive | `transcript.rs:2062-2110`; `controls.rs:524-557` |

Classification counts: residual 9, fixed 0, stale 0, new 0. Product defect count: 9.

## Exact defect reproduction steps

1. **D1 running Think propagation:** run a reasoning-capable turn. While assistant status is running and reasoning chunks arrive before prose, inspect the Think row. It is projected without the assistant row status and rendered through `reasoning_row_model(text, false, open, true)`, so it cannot enter the oracle running state.
2. **D2 Think chrome/shimmer/typography:** open or stream any reasoning row and compare collapsed/hover/expanded/running frames with the web oracle. The candidate always uses `think-outline`, has no caller of `TextShimmer`, uses ordinary ellipsis clipping for streaming previews, and keeps fixed 13/20/22px expanded-body metrics.
3. **D3 nested reset:** expand Think inside a completed process, collapse the parent Turn, then reopen it. Oracle resets nested disclosure when hidden/collapsing; GPUI retains `reasoning:<seq>` in `process_open_rows` and restores it expanded.
4. **D4 terminal always-open:** create two stopped/failed turns containing reasoning/tool rows. Oracle keeps live/stopped/failed turns open and non-collapsible. GPUI folds all but the latest control row while suppressing the only footer control on stopped/failed rows.
5. **D5 running row:** start any turn. Oracle shows sweeping shimmer, tabular elapsed numerals, and conditionally visible divider. GPUI shows plain proportional text and always paints the divider.
6. **D6 disconnected elapsed:** start a turn, disconnect backend/network, and watch elapsed time. Oracle passes `paused={disconnected}` and freezes; GPUI injects `Utc::now()` on each tick with no paused input.
7. **D7 whale animation:** start any turn and observe the whale for an oracle animation cycle. The byte-identical APNG is passed to GPUI's generic PNG decoder path, which produces one frame.
8. **D8 presentation policy:** set Work details to Verbose or alter folded-replies/collapse timing and reload a multi-step completed turn. Oracle behavior follows `presentationPolicyFor`; GPUI only mirrors the settings rows and does not consume policy in the transcript fold pipeline.
9. **D9 motion:** toggle a completed turn and compare chrome frame-by-frame. Oracle uses a 100ms transition and masked opposed shimmer steps; GPUI instantly rotates/recolors and the primitive shimmer implementation remains opacity-based and uncalled.

## Important candidate delta

`fleet48-to-candidate-focused.diff` shows the candidate removed `text_shimmer` imports/calls from `u116b/reasoning.rs` and `u126a/running.rs`. This is **not** a fix: the oracle requires active opposed-mask shimmer. It changes the observable failure from "wrong opacity pulse where reachable" to "no shimmer at all"; in the production flat path D1 already prevented active Think shimmer.

## Artifact index

- `result.json` — machine-readable lane result.
- `pass-fail-matrix.json` — complete pass/fail/defect matrix with oracle and Rust references.
- `static-structural-checks.json` — exact structural predicates and line references.
- `relevant-source-hash-comparison.json` — fleet45/fleet48/candidate hashes for relevant files.
- `candidate-key-sections.txt` — exact candidate excerpts with line numbers.
- `oracle-key-sections.txt` — oracle excerpts with line numbers.
- `mechanical-pure-helper-results.json` — 5,911-case pure-helper comparison corpus results.
- `apng-asset-comparison.json` — whale asset hash/chunk comparison, no binary copied.
- `binary-verification.json` and `runtime-probes.log` — runtime freshness blockage.
- `fleet48-to-candidate-focused.diff`, `fleet48-to-candidate-relevant-name-status.txt`, `fleet48-to-candidate-relevant-diffstat.txt` — candidate delta evidence.
- `commands.txt` — exact command representatives.
