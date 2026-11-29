# fleet51 thinking/running rows residual validation

Lane: `thinking-rows-residual`  
Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (exact `git show` reads only; no branch switch)  
Oracle: TypeScript/React oracle at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **FAIL — 8 defect surfaces remain unresolved**. The fleet45 terminal-turn defect is fixed for its user-visible invariant: Error/Aborted/Interrupted process rows now stay visible. A non-typed localized-label implementation caveat remains, but no current user-visible divergence was proven because the same locale function generates and compares those labels.

## Freshness and scope controls

- Build manifest: `/Users/devin/dsh-fleet51-runtime/build-manifest.json`, candidate commit exactly `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`, `built_at` `2026-11-29T09:24:01.185045+00:00`.
- Binary paths used only for validation: `/tmp/dshcentralrel-target/release/dsh` and `/tmp/dshcentralrel-target/release/dsh-gpui`.
- `binary-freshness.json` records exact sha256 and size matches for both binaries. It also transparently records that individual inode mtimes (`09:17:15`/`09:20:52` UTC) differ from the manifest's common build-finish mtimes (`09:24:01`); because both hashes and sizes match the manifest exactly, the bytes are the manifest-described candidate artifacts.
- No product source edited, no commits/pushes/PRs, no branch switching, no cargo builds, no dependency installs, no extra worktrees.
- Artifact directory contains only text/JSON/scripts/screenshots; no binaries, target trees, node_modules, payload caches, or runtime state copied.

## Mechanical/static evidence

- `candidate-key-sections.txt` — exact candidate excerpts with line numbers, read using `git show 43a8b500...:path`.
- `oracle-key-sections.txt` — oracle excerpts with line numbers.
- `static-structural-checks.json` — exact-source structural checks.
- `mechanical-pure-helper-results.json` — pure-helper corpus: **5,911 paragraph cases plus signature corpus, zero mismatches**.
- `apng-asset-comparison.json` — whale bytes are identical and contain `acTL`; integration remains defective because the GPUI image pipeline decodes PNG as one frame.
- `fleet50-to-candidate-focused.diff` / `fleet50-to-candidate-relevant-diffstat.txt` — exact delta since the previous lane candidate. Relevant crates were mostly unchanged; `main.rs` gained `completed_process_rows` terminal `always_open` handling and process-group interactions, while `transcript.rs` gained process disclosure/inspect IDs. `running.rs`, `reasoning.rs`, and `controls.rs` did not receive oracle shimmer/pause/tabular fixes.

## Defect matrix summary

See `pass-fail-matrix.json` for the complete machine-readable matrix, reproduction steps, and oracle/candidate references.

| id | surface | fleet45 classification | result |
|---|---|---:|---|
| D1 | streaming Think row running-state propagation | residual | **fail** — production row still hard-codes `running=false` |
| D2 | Think shimmer/disclosure/chrome/typography | residual, changed | **fail** — renderer now has no `text_shimmer` call; primitive remains opacity pulse |
| D3 | nested Think disclosure reset when Turn folds | residual | **fail** — no `disclosureReset` equivalent |
| D4/F1 | terminal Turn process always-open invariant | **fixed** | **pass** — typed terminal filtering now keeps process rows visible; localized-label chrome caveat recorded but not counted as a defect |
| D5 | running status shimmer/tabular numerals/divider | residual, changed | **fail** — plain text, no shimmer or `tnum`, unconditional divider |
| D6 | elapsed freeze while disconnected/paused | residual | **fail** — no paused input; wall-clock `Utc::now` continues |
| D7 | running whale animation | residual | **fail** — APNG asset correct but `gpui::img` PNG path yields one frame |
| D8 | presentation policy/collapse generation state | residual, changed | **fail** — settings update only settings rows; flat pipeline remains policy-free and former local latest-default behavior was removed rather than replaced with oracle policy |
| D9 | footer transition and primitive shimmer implementation | residual | **fail** — instantaneous chrome state; opacity pulse rather than opposed sweep/highlight masks |

## Passing subchecks

| id | surface | result |
|---|---|---|
| P1 | pure reasoning text/summary preparation | **pass** — zero mismatches over mechanical corpus |
| P2 | elapsed duration fragments and closed-turn label decision | **pass** |
| P3 | whale source asset bytes | **pass** — byte-identical APNG |
| P4 | closed Turn footer numeric fragments | **pass** — closed footer uses code font with `tnum`; running row does not |
| P5 | terminal process-row visibility | **pass** — typed `always_open` filtering now exists for Error/Aborted/Interrupted |
| P6 | binary freshness | **pass** — exact commit, sha256, and size match |

## Key exact-source findings

1. `Row::Reasoning` still has only `seq/text/language` (`transcript.rs:92-96`); browser projection still omits status for reasoning (`transcript.rs:555-560`); production uses `reasoning_row_model(text, false, ...)` (`transcript.rs:1629`). Oracle `ReasoningRow.tsx:49-67,86-102` requires running state, latest completed paragraph behavior, `data-state=running`, and DisclosureRow running propagation.
2. `render_reasoning_row` has no `text_shimmer` call at exact candidate; `model.running` only changes color at `reasoning.rs:190`. The primitive at `controls.rs:527-557` is an opacity animation, not the oracle's translated 105-degree mask/highlight pair (`TextShimmer.module.css:34-77`).
3. No `disclosureReset` or generation equivalent exists in `main.rs`; `process_open_rows` directly retains `reasoning:<seq>` keys (`main.rs:20043-20071`).
4. `completed_process_rows` now computes typed `always_open` for Error/Aborted/Interrupted (`main.rs:1376-1383`) — fixing the fleet45 user-visible terminal filtering defect. The renderer still infers noncollapsibility with `label == localized stopped/failed` (`transcript.rs:2063-2065`) because `Row::TurnStatus` does not carry the typed end reason; this is recorded as an implementation caveat, not a counted defect, because the same locale function currently generates and compares the labels.
5. `render_running_status` has no paused parameter, no shimmer call, and no tabular font feature (`running.rs:42-89`). `main.rs:19818-19823` injects `Utc::now` directly.
6. `running.rs:37` passes the PNG directly to `img`. GPUI 0.2.2 `img.rs:634-689` expands GIF/WebP frames but decodes all other formats, including PNG/APNG, into a single frame.
7. `transcript_settings` occurs only as a settings-row entity/update/display (`main.rs:4566,6005,6203,7732,7846,18174`); no `presentationPolicyFor`, `answerStep`, `interleavedInput`, or `foldCompletedTurns` policy term occurs in the flat transcript pipeline.

## Runtime probe status

A serialized runtime driver was prepared at `run-runtime.py` using the manifest-described `dsh-gpui` only. It writes its owner/pid inside `/tmp/dsh51-runtime-lock`, waits rather than stealing the lock, uses an isolated temporary home/project, and removes that temporary state in `finally`. The probe waited 300 seconds (09:29:00–09:34:00 UTC) but never acquired the lock because other fleet51 lanes continuously owned it; owner observations are in `runtime-summary.json` and `runtime-actions.jsonl`. No GUI process was launched, no screenshots were captured, and no stale binary was used. Static exact-source evidence above is decisive independent of runtime visual capture.
