# fleet47 thinking-rows-residual validation evidence

Lane: `thinking-rows-residual` — Think/reasoning rows, running rows, shimmer, elapsed time, paragraph/state transitions, nested disclosure state, and Turn-process folding versus the TypeScript/React oracle.  
Exact candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (`devin/vm3-central6eebbc-ui-validation`, centraleb integration)  
Fleet45 baseline candidate: `94dca89161d346718661593dcac0d0b06be36273`  
Oracle: `/Users/devin/repos/deepseek-harness` at clean HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Result: **FAIL — all 9 fleet45 defects remain residual; 0 fixed; 0 stale; 0 new lane defects found; 5 supporting passes remain/pass anew**  
Generated: 2026-11-29T07:01Z

## Verdict

The centraleb candidate does not implement oracle-equivalent thinking/running rows. This is not a hand-waved similarity judgment and not a blind copy of fleet45: every lane-relevant implementation file was re-read from immutable candidate commit `a70f8725f89a66a9ba425bb05e98adaf4003fe28` with `git show`, hashed, mechanically checked, and compared against the oracle. The decisive result is stronger than textual similarity:

- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs` — byte-identical to fleet45.
- `rust/crates/client/ui-chat/src/units/u116b/reasoning.rs` — byte-identical.
- `rust/crates/client/ui-chat/src/units/u115a/assistant.rs` — byte-identical.
- `rust/crates/client/ui-chat/src/units/u126a/running.rs` — byte-identical.
- `rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs` — byte-identical.
- `rust/crates/client/ui-primitives/src/units/u131b/controls.rs` — byte-identical.
- `rust/crates/client/ui-core/src/chat/format.rs` — byte-identical.
- `rust/apps/dsh-gpui/src/main.rs` changed elsewhere (subagent panel/workspace/settings/shell wiring), but stable-anchor byte comparison shows the lane-critical process filter/running injection region, process-open toggle region, and running-clock region are exactly unchanged. See `relevant-source-hash-comparison.json`.

Thus wave26 and the central `eb495ec3` visual-parity merge did not repair this lane's production surface. The exact grep corroboration is in `exact-grep-checks.txt`; structural booleans are in `static-structural-checks.json`; full line-numbered evidence is in `candidate-source-excerpts.txt` and `oracle-source-excerpts.txt`.

## Runtime freshness and serialization

The runtime manifest was present, current, and exact-candidate:

- manifest: `/Users/devin/dsh-fleet47-runtime/build-manifest.json`
- `candidate_commit`: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`
- built at: `2026-11-29T06:54:46.166035+00:00`
- `dsh-gpui` sha256 verified: `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`
- `dsh` sha256 verified: `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0`
- verification details and mtimes: `binary-verification.json`

No GUI/app process was launched. At the runtime decision point `/tmp/dsh47-runtime-lock` was held by sibling lane `stop-click-cancel-residual` (`pid=34942`, acquired `2026-11-29T07:00:40.655651Z`). The lock was not acquired or stolen; observations are in `runtime-lock-observations.jsonl`. Because the defect-bearing production source is byte-identical to the already validated fleet45 source and the exact candidate source itself proves unreachable/incorrect behavior, a smoke screenshot could not overturn the static verdict. Runtime is therefore reported as **not launched / serialization-contended**, not as a pass or as weakening evidence.

## Exact oracle/candidate comparison highlights

### D1 — streaming Think rows cannot enter running state (residual, major)

Oracle `ReasoningRow.tsx:49-67,86-102` accepts `running`, selects `latestCompletedParagraphFirstLine` while running, emits `data-state=running`, and passes `running` into `DisclosureRow`. Candidate production instead:

- `transcript.rs:92-96` — `Row::Reasoning` has only `seq/text/language`; no running bit.
- `transcript.rs:555-560` — browser reasoning projection omits `row.status` while assistant text uses `row.status == "running"` at `:552`.
- `transcript.rs:1629` — production flat row hard-codes `reasoning_row_model(text, false, open, true)`.
- `transcript.rs:1927-1932` — that hard-coded production flat path renders reasoning rows.
- `assistant.rs:272-330` contains a running-capable helper, but exact grep in `exact-grep-checks.txt` shows no production caller in `rust/crates` or `rust/apps`.

Reproduction: run a reasoning-capable turn; while reasoning chunks arrive before prose, the Think row cannot enter oracle running state, so running summary behavior and active shimmer cannot occur.

### D2 — Think shimmer/chrome/clipping/typography diverge (residual, major)

Oracle `DisclosureRow.tsx:74-84,114-117` uses idle/hover chevron-down affordance and row-scoped shimmer; `TextShimmer.tsx:37-55` plus `TextShimmer.module.css:34-77` implement opposed translated sweep/highlight layers with a 105° mask in 48 steps. Candidate:

- `reasoning.rs:170-174` uses static `think-outline` when collapsed and has no `chevron-down` occurrence.
- `reasoning.rs:194-207` uses nowrap/ellipsis-style clipping rather than oracle streaming fade/clip treatment (`ReasoningRow.module.css:59-76`).
- `reasoning.rs:222-230` keeps fixed `pl=22`, `text=13`, `line-height=20` body metrics rather than oracle delta-aware geometry.
- `controls.rs:524-557` overlays duplicate text and animates `element.opacity(delta)`; there are no translate/mask/sweep layers. Even when active, this is an opacity pulse, and production reasoning rows cannot be active because of D1.

### D3 — nested Think disclosure survives parent folding (residual, major)

Oracle `ChatNodeSeat.tsx:122-130` increments a `disclosureReset` generation when process content becomes hidden/collapsing; reasoning disclosure state is reset through that generation. Candidate `main.rs:20187-20230` stores manual `reasoning:<seq>` keys in `process_open_rows`; `main.rs:19919-19949` filters process rows without resetting nested keys. Exact grep finds no product `disclosureReset`/`disclosure_reset` equivalent.

Reproduction: expand Think inside a completed process, collapse the parent Turn, reopen it. Oracle resets Think collapsed; GPUI restores the stale expanded nested state.

### D4 — stopped/failed process always-open invariant missing (residual, major)

Oracle `turn-process.ts:49-58` keeps open live, aborted, interrupted, and error Turns; `TurnProcessNodeView.tsx:14-20,45-59` disables collapse but keeps content open; `ChatNodeSeat.tsx:61-71` enforces always-open before stored state. Candidate:

- `main.rs:19894-19949` chooses only the latest completed turn by default and has no terminal-reason/always-open exception in the process filter.
- `transcript.rs:2046-2048` suppresses footer disclosure by comparing localized label strings, not typed end reason.
- `transcript.rs:2063-2110` therefore removes the only reopen control for stopped/failed rows while older terminal-error turns can still be folded away.

Reproduction: create two stopped/failed turns with reasoning/tool rows. Oracle keeps both open and non-collapsible; GPUI folds the older one and supplies no control capable of reopening it.

### D5 — running status shimmer/numerals/divider diverge (residual, major)

Oracle `RunningStatus.tsx:41-45` uses oracle `TextShimmer`; `ChatView.module.css:237-264,276-279` gives numeric stability and conditional divider visibility. Candidate `running.rs:72-102` concatenates elapsed fragments into a plain string, passes it to the opacity-pulse primitive, contains no `tnum` shaping, and paints the divider unconditionally at `running.rs:82-90`.

Reproduction: start any turn and compare the Deep diving row; GPUI pulses opacity, elapsed digits can jitter proportionally, and the divider is always visible.

### D6 — elapsed does not freeze while disconnected/paused (residual, major)

Oracle `RunningStatus.tsx:10-32` accepts `paused` and does not advance its clock while paused; `ChatFlow.tsx:32-46,94-98` derives pause from disconnected/connecting state. Candidate `running.rs:45-65` has no paused input. `main.rs:6380-6395` notifies every second whenever a turn start exists, and `main.rs:19963-19968`/`20134` inject wall-clock `Utc::now` regardless of connection observability.

Reproduction: start a turn, disconnect backend/network, watch elapsed. Oracle freezes at last observable duration; GPUI keeps advancing.

### D7 — whale APNG remains static in GPUI (residual, major)

The whale asset bytes are still exactly identical and contain APNG chunks (`apng-asset-comparison.json`). Oracle `RunningWhaleTail.tsx:6-18` plus CSS animates it. Candidate `running.rs:28-39` passes the PNG directly to `gpui::img`. Exact installed `gpui-0.2.2 src/elements/img.rs:634-689` expands frames only for GIF/WebP; PNG falls through to `SmallVec::from_elem(Frame::new(data), 1)`. The candidate lockfile still selects `gpui 0.2.2` (`exact-grep-checks.txt`).

Reproduction: start any turn and observe the whale through one oracle animation cycle; it does not swim/tail-animate in GPUI.

### D8 — Turn collapse presentation policy is not consumed (residual, major)

Oracle `presentation-policy.ts:7-23,25-86`, `stores.ts:28-44`, and `ChatNodeSeat.tsx:61-117` implement verbose/no-fold, folded replies, collapse timing, answer-step generation, interleaving, and group-part policy. Candidate `main.rs:5826-5842,7480-7501,7605-7630` only writes/mirrors settings rows. The flat transcript pipeline at `main.rs:19894-19949` and open-state logic at `main.rs:20187-20230` is byte-identical to fleet45 and contains no `transcriptView`, `collapseTiming`, `foldedReplies`, `answerStep`, or `presentationPolicy` consumption.

Reproduction: set Work details to Verbose or alter folded-replies/collapse timing, then reload a multi-step completed turn. Oracle follows policy; GPUI transcript behavior is unchanged.

### D9 — footer micro-transition/primitive shimmer not equivalent (residual, minor)

Oracle `TurnProcessNodeView.module.css:15-18,30-40,57-61` has a 100ms chevron/color transition; oracle shimmer uses opposed translated masks in 48 steps. Candidate `transcript.rs:2063-2110` rotates/hover-colors immediately with no animation/transition, and `controls.rs:524-557` remains the opacity-pulse duplicate-text implementation.

## Passing/narrow parity evidence

- **P1 pass:** pure reasoning paragraph/signature preparation still matches over 5,911 generated paragraph cases plus signature cases, zero mismatches (`mechanical-pure-helper-results.json`; oracle `ReasoningRow.tsx:12-33`, `reasoning-text.ts:8-24`; candidate `reasoning.rs:14-94`, `format.rs:126-153`).
- **P2 pass:** duration fragments and closed-turn footer label decisions match the mechanical corpus (`format.rs:194-229`, `turn_process_view.rs:119-174`).
- **P3 pass:** whale source bytes are byte-identical APNG; integration remains defective as D7.
- **P4 pass:** closed Turn footer numeric fragments use code font/tabular numerals (`transcript.rs:917-964`); this narrow parity does not cover running elapsed.
- **P5 pass:** exact fleet47 binary hashes/sizes/mtimes verify against the fresh manifest (`binary-verification.json`).

## Fleet45 overlap classification

| id | fleet45 overlap | severity | surface |
|---|---|---:|---|
| D1 | residual | major | streaming Think row state propagation |
| D2 | residual | major | Think shimmer, disclosure chrome, streaming clipping, typography |
| D3 | residual | major | nested Think disclosure reset across parent fold |
| D4 | residual | major | stopped/failed process always-open invariant |
| D5 | residual | major | running shimmer, elapsed numeric stability, divider |
| D6 | residual | major | paused/disconnected elapsed freeze |
| D7 | residual | major | whale APNG animation |
| D8 | residual | major | Turn collapse presentation policy/open generation |
| D9 | residual | minor | footer micro-transition and primitive shimmer |

Fleet45 sometimes annotated “partially changed” relative to fleet44. For fleet47 the lane-relevant implementation is byte-identical to fleet45, so the accurate classification is simply **residual**. No relevant defect is fixed or stale, and no new lane defect was identified.

## Artifact inventory

Machine-readable/small evidence only; no binaries, `node_modules`, target directories, payload caches, or runtime trees copied:

- `result.json`, `pass-fail-matrix.json`, `static-structural-checks.json`
- `relevant-source-hash-comparison.json`, `relevant-diff-stat.txt`, `main-diff-hunk-headers.txt`, `exact-grep-checks.txt`
- `candidate-source-excerpts.txt`, `oracle-source-excerpts.txt`, `main-relevant-excerpt.txt`
- `mechanical_compare.py`, `mechanical_compare.log`, `mechanical-pure-helper-results.json`
- `apng-asset-comparison.json`, `gpui-img-frames-excerpt.txt`
- `binary-verification.json`, `runtime-lock-observations.jsonl`
- `commands.txt`, `validation-generated-at.txt`

No product source was edited; no commit/push/PR/branch switch; no cargo build, broad test suite, dependency install, or extra worktree; no temp runtime state was created.
