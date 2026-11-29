# fleet55 thinking-rows-residual validation evidence

Lane: `thinking-rows-residual`  
Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (direct central `gpui-rust-rewrite` snapshot)  
Baseline evidence revalidated, not copied: fleet54 candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
Oracle: TypeScript/React at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Result: **FAIL — 8 thinking/running-row defect surfaces remain residual; terminal stopped/failed always-open invariant remains fixed; 6 supporting passes**  
Generated: 2026-11-29T12:26:30Z

## Verdict

Exact-commit static evidence is decisive at `973e20525b92dc7cd03d9f693c4dac30531dc9eb`: production GPUI thinking rows still cannot enter the oracle running state, Think/running shimmer is absent or non-oracle, elapsed cannot pause while disconnected, the whale APNG is decoded through GPUI's one-frame PNG path, nested disclosure reset is absent from production wiring, production collapse/open behavior does not consume presentation policy, and footer micro-transitions remain missing.

This lane did not blindly copy fleet54. It reread exact candidate source with `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:<path>`, regenerated oracle and candidate excerpts, reran the 5,911-case mechanical corpus and all 25 structural checks, compared fleet54..973e205 diffs, checked production wiring with `git grep`, verified fresh binary hashes/sizes/mtimes, and attempted a serialized deterministic runtime probe.

Fleet54..973e205 change classification:

- `rust/crates/client/ui-chat/src/units/u116b/reasoning.rs`, `rust/crates/client/ui-chat/src/units/u126a/running.rs`, `rust/crates/client/ui-chat/src/browser.rs`, `rust/crates/client/ui-chat/src/units/u115a/assistant.rs`, `rust/crates/client/ui-core/src/chat/format.rs`, and `rust/crates/client/ui-primitives/src/units/u131b/controls.rs` are byte-identical to fleet54 (`relevant-source-hash-comparison.json`).
- `transcript.rs` and `main.rs` changed, but `lane-keyword-diff-scan.json` finds **zero** added/removed diff lines containing lane-critical keywords (`reasoning_row_model`, `render_running_status`, `process_open_rows`, `completed_process_rows`, `Utc::now`, `session_running`, `RUNNING_WHALE`, `text_shimmer`, `presentation_policy`, `disclosure_reset`, `collapseTiming`, `foldedReplies`, `transcriptView`). The visible transcript diff is the separate answered-question bubble surface; main.rs changes are other fleet55 surfaces.
- Exact structural booleans at the candidate are unchanged in the decisive places (`static-structural-checks.json`: all 24 defect-shape checks true, plus the fixed D4 invariant true).

## Defect matrix

| id | fleet54 classification | severity | surface |
|---|---|---:|---|
| D1 | residual | major | streaming Think row state propagation |
| D2 | residual | major | Think row shimmer, disclosure chrome, streaming clipping, and body geometry |
| D3 | residual | major | nested Think disclosure reset across parent Turn folds |
| D5 | residual | major | running status shimmer, numeric stability, and divider visibility |
| D6 | residual | major | elapsed freeze while disconnected/paused |
| D7 | residual | major | animated running whale |
| D8 | residual | major | Turn collapse presentation policy and generation-aware open state |
| D9 | residual | minor | completed Turn footer micro-transition and primitive shimmer implementation |

Detailed reproduction steps and exact oracle/Rust references are machine-readable in `pass-fail-matrix.json`.

## Key exact-source findings

### D1 — running state cannot reach production Think rows

Oracle: `packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx:106` passes `running={streaming && i === last}` into `ReasoningRow`; `ReasoningRow.tsx:64-73,86-102` uses that bit for streaming summary selection, `data-state`, and shimmer.

Candidate exact source:

- `rust/crates/client/ui-chat/src/browser.rs:202-208` — `BrowserAssistantBlock::Reasoning` contains only `text`.
- `rust/crates/client/ui-chat/src/browser.rs:289-296` — `BrowserAssistantRow` has `status`, but blocks do not.
- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:100-104` — production `Row::Reasoning` has no running bit.
- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:591-597` — browser projection emits reasoning without carrying `row.status`.
- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1708` — production flat renderer hard-codes `reasoning_row_model(text, false, open, true)`.
- `production-wiring-check.json` — `render_assistant_markdown` has exactly one match, its definition in `u115a/assistant.rs:272`; no production GPUI shell caller. Therefore the running-capable path at `assistant.rs:317` is not user-visible production wiring.

### D2 — Think row presentation remains non-oracle

`u116b/reasoning.rs` is byte-identical to fleet54. At exact candidate lines 138-221:

- no `text_shimmer` call;
- title is plain `t(locale, "message.think")` beside constant `icon("think-outline")` at lines 157-168;
- running summary only changes to static `alias_label_shimmer` color at lines 187-193;
- summary uses `.text_ellipsis()` at line 189, not oracle fade mask plus clip;
- expanded body remains fixed `.pl(px(22.0))`, `.text_size(px(13.0))`, `.line_height(px(20.0))` at lines 214-216 rather than delta-aware geometry.

Oracle comparison: `ReasoningRow.tsx:68-102`, `ReasoningRow.module.css:59-66,73-77`, `DisclosureRow.tsx:74-117`, `TextShimmer.module.css:34-77`.

### D3 — nested disclosure state survives parent folds

`main.rs:19999` still keys reasoning disclosure as plain `reasoning:{seq}` in persistent `process_open_rows`; lines 20005-20041 toggle that key directly. `production-wiring-check.json` shows `main_disclosure_reset_mentions=[]`. Oracle `ChatNodeSeat.tsx:122-131` uses `disclosureReset` generation when content is hidden.

### D5 — running row is static/plain and divider unconditional

`u126a/running.rs` is byte-identical to fleet54. Exact candidate lines 41-85 show:

- no `paused` parameter;
- unconditional static divider `.bg(p.alias_border_l1)` at line 72;
- static whale image and plain label at lines 82-83;
- no `text_shimmer`, no tabular numeric feature, no conditional divider opacity.

Oracle comparison: `RunningStatus.tsx:25-45` uses `TextShimmer`; `ChatView.module.css:240,278` owns conditional divider visibility and `font-variant-numeric: tabular-nums`.

### D6 — elapsed cannot freeze while disconnected/paused

`main.rs:19774-19778` constructs `Row::RunningStatus` with `now_ms: chrono::Utc::now().timestamp_millis()`. `main.rs:19324-19343` ticks solely while `session_running`. Neither the renderer nor shell has a disconnected/paused freeze input. Oracle `ChatFlow.tsx:91-99` passes `paused={disconnected}` and `RunningStatus.tsx:25-35` stops the clock while paused.

### D7 — APNG asset is correct but integrated as a static PNG

`apng-asset-comparison.json`: oracle and candidate asset bytes identical, sha256 `0fd990d118113d19af7af4480f2b55d610b103451a08be6f7bf5a146823f8bd3`, `acTL` frames 60. Yet `running.rs:37` passes `RUNNING_WHALE_ASSET` directly to `img`, and `RUNNING_WHALE_REST_PATH` occurs only at its declaration (`static-structural-checks.json`). `gpui-lock-excerpt.txt` confirms GPUI 0.2.2 checksum `979b45cfa6ec723b6f42330915a1b3769b930d02b2d505f9697f8ca602bee707`; `gpui-img-frames-excerpt.txt` shows its PNG fallback creates exactly one `Frame`.

### D8 — presentation policy remains unwired

`main.rs:7545-7566` reads `transcriptView`, `collapseTiming`, and `foldedReplies` only to update the transcript settings row. `main.rs:19754-19760` then calls the same policy-free `completed_process_rows`; `main.rs:1268-1327` implements the flat manual-open filter. `production-wiring-check.json` shows no `presentation_policy`/`ChatPresentationPolicy` mention in the shell and no production caller of the policy-aware `u115a/view.rs` migration unit. Oracle `presentation-policy.ts:1-109` and `ChatNodeSeat.tsx:61-117` own the policy/default-open behavior.

### D9 — footer and shimmer micro-transitions remain missing/non-oracle

`transcript.rs:2173-2186` rotates the footer chevron instantly through `with_transformation`; no transition/animation equivalent exists in that row implementation. `controls.rs:527-557` implements shimmer as opacity over duplicate text (`element.opacity(delta)` at line 554), not the oracle opposed translated masks; and neither reasoning nor running production callers use even that primitive. Oracle `TurnProcessNodeView.module.css:17,36,60` has 100ms transitions; `TextShimmer.module.css:34-77` owns the masked sweep.

## Passes and fixed surface

| id | classification | surface |
|---|---|---|
| P1 | still passing | pure reasoning text/summary preparation |
| P2 | still passing | elapsed duration fragments and closed-turn label decision |
| P3 | still passing | running whale source asset bytes |
| P4 | still passing | closed Turn footer numeric fragment shaping |
| P5 | new candidate verified | fresh binary manifest and hashes |
| P6 | fixed and still fixed | terminal stopped/failed Turn always-open invariant |

P6 exact evidence: `main.rs:1289-1293` treats `Error`, `Aborted`, and `Interrupted` as `always_open`; `main.rs:1321` keeps non-process rows visible and process rows controlled by that invariant; `static-structural-checks.json` has `D4_terminal_always_open_present=true`. This matches oracle `turn-process.ts:49-58` / `ChatNodeSeat.tsx:61-66` at the user-visible invariant level.

## Mechanical comparison

`mechanical_compare.py` reran the pure helper corpus at this validation iteration:

- 5,911 paragraph cases
- 14 reasoning signature cases
- 12 duration cases
- zero mismatches (`mechanical-pure-helper-results.json`)

The compared Rust files owning those pure helpers are byte-identical to fleet54 (`relevant-source-hash-comparison.json`), and the current exact source excerpts are in `candidate-source-excerpts.txt` / `candidate-focused-excerpts.txt`.

## Binary freshness

`/Users/devin/dsh-fleet55-runtime/build-manifest.json` is present, complete, and names candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`, built at `2026-11-29T12:16:25.255056+00:00`.

`binary-verification-complete.json` records verification at `2026-11-29T12:26:01.575374Z`:

- `/Users/devin/dsh-fleet55-runtime/dsh`: sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`, size 60,532,864, runtime-copy mtime `2026-11-29T12:16:25.071842Z` — match
- `/Users/devin/dsh-fleet55-runtime/dsh-gpui`: sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`, size 60,422,256, runtime-copy mtime `2026-11-29T12:16:25.150272Z` — match
- `/tmp/dshcentralrel-target/release/dsh` and `dsh-gpui`: same hashes/sizes — match

No binary was copied into artifacts.

## Runtime evidence

Runtime status: **blocked-lock-busy**. The lane prepared a deterministic lane-local OpenAI-compatible reasoning stream on port 55555 and an isolated profile under `/tmp/dsh55-thinking-rows-residual`, but never launched the GUI because `/tmp/dsh55-runtime-lock` remained owned by other fleet55 lanes for the full serialized 300-second wait (`runtime-summary.json`, `runtime-actions.jsonl`).

- lock wait start/probe start: `2026-11-29T12:20:23.864008Z`
- lock wait end: `2026-11-29T12:25:23.945883Z`
- lock acquired: false
- GUI launched: false
- launch time: none
- screenshot time/count: none / 0
- process tree left behind: none; `/tmp/dsh55-thinking-rows-residual` absent after the probe

Observed serialized owners included memory-base-light, double-escape-cancel-residual, workspace-ownership-race, prompt-error-cancel-surface, stop-click-cancel-residual, workspace-relaunch-autoselect-rpc, hero-session-list-visual, plugin-invoke-registry-residual, and right-sidebar-start-cards-residual. The lock was never stolen.

The absence of runtime screenshots does not weaken the exact static proof: D1 makes running Think state unreachable in production, while D5-D9 are directly visible in byte-identical or structurally confirmed exact source.

## Exact-source provenance and artifact index

- Candidate authority: `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout was not used as authority.
- Oracle authority: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Exact excerpts: `candidate-source-excerpts.txt`, `candidate-focused-excerpts.txt`, `candidate-key-excerpts.txt`, `oracle-source-excerpts.txt`.
- Source locations: `source-locations.json`, `oracle-locations.json`.
- Structural checks: `static-structural-checks.json` (all expected shapes present).
- Mechanical corpus: `mechanical_compare.py`, `mechanical_compare.log`, `mechanical-pure-helper-results.json`.
- Fleet54 comparison: `relevant-diff-files.txt`, `relevant-blob-hash-comparison.txt`, `relevant-source-hash-comparison.json`, `fleet54-to-candidate-transcript-main.diff`, `lane-keyword-diff-scan.json`.
- Production wiring precision check: `production-wiring-check.json`.
- APNG evidence: `apng-asset-comparison.json`, `gpui-lock-excerpt.txt`, `gpui-img-frames-excerpt.txt`.
- Binary evidence: `binary-verification.json`, `binary-verification-complete.json`.
- Runtime evidence: `run-runtime.py`, `runtime-actions.jsonl`, `runtime-summary.json`, `run-runtime.stdout.log`, `run-runtime.stderr.log`.
- Commands: `commands.txt`.

## Constraints observed

No product source was edited; no commits, pushes, PRs, or branch switches; no cargo builds, broad test suites, dependency installs, or extra worktrees. The runtime lock was never stolen. Artifacts contain only logs/JSON/small excerpts/scripts; no binaries, node_modules, payload caches, target dirs, or runtime extraction trees were copied. Lane temp state is absent.
