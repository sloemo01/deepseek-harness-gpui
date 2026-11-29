# fleet58 lane `thinking-rows-residual` — evidence

Candidate under validation: `725e33f29b3c3e336fa9aade145c7de68d95701b` (direct central `gpui-rust-rewrite` snapshot).  
Immediate baseline: fleet57 candidate `4265dcaee0524760e053106a80a1dab890e3831f`, whose lane artifacts reported 8 residual defects (D1, D2, D3, D5-D9). Those artifacts were used only as a baseline map; every verdict below was re-derived from exact `git show 725e33f2...:<path>` source and exact oracle files.

**Verdict: FAIL — 7 defect surfaces remain.** One fleet57 surface (D1, running-state propagation into streaming Think rows) is fixed at this candidate. D2 is materially changed and partly fixed: running summaries now have a fade/sweep implementation and expanded Think headers are pinned while scrolling, but the complete oracle shimmer/chrome contract is still not implemented. No new thinking/running-row regression was identified statically.

## Artifact index

- `pass-fail-matrix.json` — machine-readable row verdicts.
- `result.json` — lane result and defect inventory.
- `fleet57-candidate-blob-comparison.json` — exact blob hashes for all lane-relevant Rust files.
- `fleet57-to-candidate-lane-files.txt`, `fleet57-to-candidate-lane-diffstat.txt`, `fleet57-to-candidate-thinking-diff.patch` — exact candidate delta.
- `candidate-thinking-excerpts.txt`, `candidate-main-excerpts.txt` — numbered exact candidate excerpts.
- `oracle-thinking-files.txt` — numbered oracle excerpts.
- `binary-manifest-verification.json` — fresh runtime manifest and sha256 verification.
- `runtime-lock-probes.json` — serialization probes; the lock was never stolen.
- `commands.txt` — exact command families used.

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet58-runtime/build-manifest.json` is present and current:

- `candidate_commit`: `725e33f29b3c3e336fa9aade145c7de68d95701b` — exact match.
- `built_at`: `2026-11-29T14:26:27.184922+00:00`; `build_exit`: 0.
- `dsh` sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, size 62089632 — matches manifest.
- `dsh-gpui` sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, size 60798768 — matches manifest.
- local mtimes: `2026-11-29T06:26:26-0800` (`dsh`) and `2026-11-29T06:26:27-0800` (`dsh-gpui`), consistent with manifest.

Runtime GUI measurement was **not performed** because `/tmp/dsh58-runtime-lock` was continuously owned by other lanes at probes around 14:27:46Z, 14:28:15Z, and 14:30:07Z (`tool-rows-residual`, `memory-base-light`, then `hero-session-list-visual`). The lock was never stolen and no dsh/GUI process was launched. This does not weaken the fail verdicts: each residual failure is a structural absence or byte-identical defective implementation visible in source. Runtime also was not needed to prove the D1 fix because the complete production dataflow is statically present.

## What changed since fleet57 on this lane's files

Exact lane diffstat (see `fleet57-to-candidate-lane-diffstat.txt`): `main.rs` +274-ish changed lines, `browser.rs`, `u115a/transcript.rs`, `u115a/assistant.rs`, `u116b/reasoning.rs`, `u120d/assistant.rs`, and `u120d/turn_process.rs` changed. Meanwhile the following defect-bearing files are byte-identical to fleet57 (blob proof in `fleet57-candidate-blob-comparison.json`):

- `rust/crates/client/ui-chat/src/units/u126a/state.rs` — `bea748f25ef6ff2f15dc6e068fe004325f7f332b`
- `rust/crates/client/ui-chat/src/units/u126a/running.rs` — `e58c8b4bfb25a86bd1db8e2e1d63f43ac4a29753`
- `rust/crates/client/ui-primitives/src/units/u131b/controls.rs` — `41e5e1be4153e4674f6309406c5b2a7dc31ef8c7`

`u116b/reasoning.rs` changed substantially (`ede3480e2af1...` → `07210198b882...`), so D2 was re-reviewed line-by-line rather than copied.

## Oracle comparison and row verdicts

### D1 — streaming Think row running-state propagation — FIXED / PASS

Oracle contract:

- `AssistantNodeView.tsx:54` passes `streaming={data.status === 'running'}`.
- `AssistantMarkdown.tsx:106` passes `running={streaming && i === last}` into `ReasoningRow`.
- `ReasoningRow.tsx:42,64-67,90,101` uses that live flag for summary choice, state, preview, and header shimmer.

Candidate evidence:

- `u115a/transcript.rs:105-110` adds `running: bool` to `Row::Reasoning`.
- Browser production projection at `u115a/transcript.rs:589-604` iterates assistant blocks and emits `running: row.status == "running" && index + 1 == row.blocks.len()` — mechanically the same trailing-block rule as the oracle.
- `browser.rs:1170-1175` maps `AssistantStatus::Running` to `"running"`; `u120d/assistant.rs:441-447` defines running as the absence of a settled/interrupted final node.
- Production shell uses browser rows at `main.rs:19964-19972`, not the legacy snapshot-only row path.
- `u115a/transcript.rs:1707-1727` accepts `running` and passes it to `reasoning_row_model`; `u116b/reasoning.rs:134-140` selects latest-completed-paragraph vs first-line semantics from that flag.
- Candidate unit coverage at `u115a/transcript.rs:2280-2302` asserts only the trailing reasoning block is running while streaming and none is running after settlement.

Conclusion: the fleet57 hard-coded `false` defect is fixed in the production browser-transcript path. The still-callerless `u115a/assistant.rs` renderer is not the production path and does not reverse the fix.

### D2 — Think row shimmer, streaming clipping, sticky/body chrome — RESIDUAL FAIL, PARTIALLY FIXED/CHANGED

Improvements now present at candidate:

- `u116b/reasoning.rs:246` applies ellipsis only when not running; the running line is clipped without ellipsis, closer to oracle `ReasoningRow.module.css:63-66`.
- `u116b/reasoning.rs:249-287` adds an animated multi-band shimmer overlay over the summary.
- `u116b/reasoning.rs:288-306` adds a 48px right-edge gradient fade.
- `u116b/reasoning.rs:311-349` moves expanded rows into `PinnedReasoning`; `reasoning.rs:366-430` clamps/paints the header against the content-mask top, structurally implementing the oracle sticky behavior in `ReasoningRow.module.css:15-22`.

Remaining oracle mismatches:

1. **Shimmer scope is wrong.** Oracle `DisclosureRow.tsx:114-117` wraps the *complete header content* in active `TextShimmer` — title plus collapsed content. `ReasoningRow.tsx:70-75` marks the separator as shimmer decoration and nests summary text in the shimmer. Candidate animates only the summary overlay (`reasoning.rs:249-287`); the `Think` title is plain static text at `reasoning.rs:215-220`, and the separator dot is a static color at `reasoning.rs:223-230`.
2. **Shimmer mechanics are not the oracle mechanics.** Oracle `TextShimmer.module.css:34-77` uses a clipped decorative copy, `mask-image: linear-gradient(105deg, transparent 0%, black 40% 60%, transparent 100%)`, opposite transforms, `steps(48,end)`, 1.5s duration, 0.3s delay, and reduced-motion removal. Candidate uses five horizontal 6%-width alpha bands (`reasoning.rs:256-281`) in a GPUI animation with no 0.3s delay and no reduced-motion gate. This is an approximation, not mechanical parity.
3. **Streaming fade is an overlay, not a mask.** Oracle `ReasoningRow.module.css:59-66` masks the text itself (`mask-image` to transparent over the last 48px). Candidate paints an opaque `alias_bg_base` gradient over the row (`reasoning.rs:288-306`), which is background-color dependent and not equivalent over non-base/highlighted backgrounds.
4. **Expanded body padding is still missing.** Oracle `.thinkBody` at `ReasoningRow.module.css:73-76` is `padding: 4px 0 4px calc(22px + delta)`. Candidate body remains `.pl(px(22.0 + delta))` only at `reasoning.rs:346`; there is no 4px vertical padding.
5. Oracle keeps collapsed content mounted and hides it through CSS (`ReasoningRow.tsx:39-40`, module css `68-71`); candidate conditionally inserts it based on `model.preview` (`reasoning.rs:221-310`). This is a lesser structural state-transition mismatch.

Conclusion: substantially improved since fleet57 but still a fail. The defect is counted once as the same D2 surface, now “residual/partially fixed,” not as a new defect.

### D3 — nested Think disclosure reset across parent Turn folding — RESIDUAL FAIL

Oracle `ChatNodeSeat.tsx:122-131` creates a `disclosureReset` snapshot store for each node and increments it when a process member becomes hidden/collapsing. Nested disclosures keyed off that context therefore reset when the enclosing Turn folds.

Candidate remains structurally absent:

- `main.rs:4640` and `main.rs:6275` still define/initialize `process_open_rows: RefCell<VecDeque<String>>`.
- `main.rs:20223-20247` still manually toggles `reasoning:{seq}`, `tool:{seq}:{call_id}`, `group:{seq}`, and `turn:{seq}` keys with 128-entry eviction. There is no enclosing-Turn reset generation and no hidden/collapsing transition signal.
- `u126a/state.rs` is byte-identical to fleet57; reset-capable logic remains test-only as previously established.

Reproduction unchanged: expand a Think row, fold and reopen its parent Turn; oracle resets nested disclosure, native retains stale open state.

### D5 — running status shimmer, tabular numerals, divider visibility — RESIDUAL FAIL

`u126a/running.rs` is byte-identical to fleet57:

- `running.rs:65-73` always paints a static 0.5px divider at `top(-4)` with `alias_border_l1`.
- `running.rs:82-83` renders the whale plus plain text label; no shimmer wrapper.
- No tabular-numeral font feature exists in this file.

Oracle:

- `RunningStatus.tsx:41-45` always creates the divider element but CSS controls visibility; `ChatView.module.css:237-245` makes it opaque only when the preceding visible row is output rather than user/input, and `ChatView.module.css:260-264` adds a reduced-motion-aware 160ms opacity transition.
- `RunningStatus.tsx:44` wraps the label in active `TextShimmer`.
- `ChatView.module.css:276-279` applies `font-variant-numeric: tabular-nums`.

Conclusion unchanged: native divider appears in states where oracle hides it, lacks transition/color mixing, and running elapsed text neither shimmers nor uses tabular numerals.

### D6 — elapsed freeze while disconnected/paused — RESIDUAL FAIL

Oracle:

- `ChatFlow.tsx:34` computes disconnected/connecting.
- `ChatFlow.tsx:96-97` passes `paused={disconnected}`.
- `RunningStatus.tsx:27-32` refrains from starting/continuing the clock while paused, freezing the displayed value.

Candidate:

- `main.rs:19998-20003` constructs `Row::RunningStatus` with `now_ms: chrono::Utc::now().timestamp_millis()` and only `holding`; there is no paused/disconnected field.
- `main.rs:19543-19571` ticks once per second while `session_running`; the loop does not observe connection state.
- `render_running_status` (`u126a/running.rs:42-48`) accepts no paused input.

Conclusion unchanged: interruption/reconnect of the client transport cannot freeze native elapsed time.

### D7 — animated running whale — RESIDUAL FAIL

`u126a/running.rs` remains byte-identical:

- `running.rs:10` names the original APNG asset.
- `running.rs:11` carries the exact oracle `REST_PATH`.
- `running.rs:30-38` simply calls `img(RUNNING_WHALE_ASSET).size(...)`; there is no explicit element id/playback integration, no reduced-motion branch, and no SVG/static-vector selection. `RUNNING_WHALE_REST_PATH` remains declaration-only.
- Exact dependency evidence (`gpui-image-animation-excerpt.txt`): locked GPUI 0.2.2 advances frames only for multi-frame decoded images and requests animation frames only when the image element has a global id (`img.rs:249-368`). More importantly, its decoder creates multiple frames only for GIF/animated WebP; PNG/APNG falls through the catch-all single-frame `image::load_from_memory_with_format` path (`img.rs:679-689`). Thus this APNG is decoded as one frame even before considering the missing id/ reduced-motion selection.

Oracle `RunningWhaleTail.tsx:10-18` renders an animated mask span and static SVG fallback; `ChatView.module.css:302-316` chooses animated mask only when masks, no-preference motion, and non-forced-colors allow it. Conclusion unchanged and now directly verified against locked GPUI behavior: oracle animates; native decodes/presents the APNG statically.

### D8 — presentation policy consumption — RESIDUAL FAIL

Oracle `presentation-policy.ts:8-23` defines mode, collapse timing, folded replies, foldCompletedTurns, grouping, live detail, and settled reasoning preview as one policy; `presentation-policy.ts:95-109` derives it live from all three settings. `ChatNodeSeat.tsx:72-117` uses `foldCompletedTurns` and `foldedReplies` in process membership/visibility decisions.

Candidate:

- `main.rs:1270-1276` `completed_process_rows(rows, turns, session, open, locale)` still has no mode/timing/folded-replies/policy input.
- `main.rs:19978-19984` invokes it with only rows, turn statuses, session key, manual open keys, and locale.
- Folding logic remains hard-coded: `main.rs:1291-1295` always-open terminal states plus manual open keys; `main.rs:1323` hides only Reasoning/Tool/Process when closed. There is no reply-retention split, collapse timing, verbose/no-fold mode, or step-grouping policy.
- Settings are synchronized only into the settings row entity at `main.rs:7587-7608` and `main.rs:7699-7722`; they do not reach transcript folding. `reasoning_row` also hard-codes `settled_reasoning_preview=true` at `u115a/transcript.rs:1718`, so compact mode cannot suppress settled previews.

Conclusion unchanged.

### D9 — Turn footer micro-transitions and shimmer primitive — RESIDUAL FAIL

`u131b/controls.rs` is byte-identical to fleet57:

- `controls.rs:524-557` implements `text_shimmer` as an opacity-animated duplicate-text overlay; the comment itself says GPUI lacks CSS masks and represents the 105° mask only through alpha. It is not the oracle clipped mask/opposite-transform sweep.
- Exact candidate grep finds `text_shimmer` only at its definition (`controls.rs:527`), with zero production callers.
- Turn footer render at `u115a/transcript.rs:2187-2202` instantaneously rotates the chevron through a transformation and `transcript.rs:2232` instantaneously hover-colors the row; there is no 100ms color/transform transition.

Oracle `TurnProcessNodeView.module.css:15-18,30-40,57-61` specifies 100ms color/chevron transitions with reduced-motion removal; `TextShimmer.module.css:34-77` owns the actual sweep. Conclusion unchanged.

## Passes / fixed behavior re-verified

- **P1 paragraph/state preparation:** `reasoning.rs:22-102` mechanically mirrors `ReasoningRow.tsx:12-33` including physical first lines, blank separators with horizontal whitespace, CRLF first-`LF` indexing, and non-empty trimmed candidates. Candidate tests at `reasoning.rs:446-490` cover streaming paragraph advance, `**` removal, signature hiding, and settled expansion. Running→settled transition uses the same rule switch (`reasoning.rs:134-140`).
- **P2 closed-turn label/duration decision:** `main.rs:1240-1256` still chooses stopped/failed/worked/took as before.
- **P3 whale asset identity:** `running.rs:11` exactly matches oracle `RunningWhaleTail.tsx:4` REST path.
- **P4 closed Turn numeric shaping:** `u115a/transcript.rs:983-1030` uses code font with `tnum` for numeric fragments and text font for prose.
- **P5 binary freshness:** hashes and sizes match the exact fleet58 manifest.
- **P6 terminal always-open invariant:** `main.rs:1291-1295` includes Error, Aborted, and Interrupted.
- **P7 expanded Think sticky/pinned header:** newly added `PinnedReasoning` (`reasoning.rs:343-430`) structurally implements oracle sticky header behavior (`ReasoningRow.module.css:15-22`) with a header-height spacer, independent header layout, clip-top clamping, and paint-after-body ordering.

## Regression scan

No new defect was identified on this lane's surfaces. The relevant fleet57→candidate diff is additive/corrective for running propagation, reasoning-row rendering, incremental assistant chunks, and turn-process state application. Files that still own the other failures (`u126a/running.rs`, `u126a/state.rs`, `u131b/controls.rs`) are byte-identical to fleet57, so they neither fixed nor regressed those surfaces.

## Constraints observed

No product source edits; no commits/pushes/PRs; no branch switches; no cargo builds; no broad test suites; no dependency installs; no extra worktrees; no deletion outside this artifact directory; no binaries/node_modules/target/runtime payload copied into artifacts; runtime lock never acquired or stolen.
