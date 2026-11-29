# fleet60 thinking-rows-residual evidence

Lane: `thinking-rows-residual`  
Exact central candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`  
Prior complete baseline consulted, not copied blindly: fleet58 `725e33f29b3c3e336fa9aade145c7de68d95701b`  
Oracle: `/Users/devin/repos/deepseek-harness`, HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, relevant oracle files clean (`oracle-source-identity.txt`)

## Verdict

**FAIL — 7 residual defect surfaces.** The D1 streaming running-state fix remains present, paragraph/state preparation still passes, binary freshness passes, and no new lane regression was found. The post-fleet58 central changes do not repair the lane defects: every lane-owning `ui-chat`/`ui-primitives` implementation file is byte-identical to fleet58, while `main.rs` changed only Browser storage/workspace ownership and related tests. Exact mechanical evidence is in `fleet58-candidate-blob-comparison.json`, `fleet58-to-candidate-lane-files.txt`, `fleet58-to-candidate-main-hunks.txt`, `candidate-excerpts.txt`, and `oracle-excerpts.txt`.

## Runtime freshness and serialization

`/Users/devin/dsh-fleet60-runtime/build-manifest.json` is for the exact candidate. Both binaries were hash/size/mtime verified before any launch consideration (`binary-manifest-verification.json`):

- manifest built_at: `2026-11-29T15:20:18.665153+00:00`
- `dsh`: sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, size 62089168, mtime `2026-11-29T15:20:18.515532+00:00`
- `dsh-gpui`: sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, size 60899936, mtime `2026-11-29T15:20:18.576134+00:00`
- verification time: `2026-11-29T15:28:52.326840+00:00`

Runtime GUI measurement was **not performed** because `/tmp/dsh60-runtime-lock` was owned by other fleet60 lanes at every probe (`runtime-lock-probes.json`: `plugin-invoke-registry-residual`, then `plugin-install-activate-residual`, then `file-rwe-tools-residual`). The lock was never stolen and no `dsh`/`dsh-gui` process was launched. This does not weaken the fail verdicts: each failure is a structural source absence or byte-identical defective implementation mechanically compared with the oracle; D1/pass evidence is likewise statically complete.

## Exact candidate delta since fleet58 on lane files

`fleet58-candidate-blob-comparison.json` proves these files are byte-identical between fleet58 and exact candidate:

- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs` — blob `28ddb5e8da4ca373ce1932935e3d9e7a5f51c28d`
- `rust/crates/client/ui-chat/src/units/u116b/reasoning.rs` — blob `07210198b88267d19d1a5dc24ffbba314d131cd5`
- `rust/crates/client/ui-chat/src/units/u126a/running.rs` — blob `e58c8b4bfb25a86bd1db8e2e1d63f43ac4a29753`
- `rust/crates/client/ui-chat/src/units/u126a/state.rs` — blob `bea748f25ef6ff2f15dc6e068fe004325f7f332b`
- `rust/crates/client/ui-primitives/src/units/u131b/controls.rs` — blob `41e5e1be4153e4674f6309406c5b2a7dc31ef8c7`
- `rust/crates/client/ui-chat/src/browser.rs` and `rust/crates/client/ui-chat/src/units/u120d/assistant.rs` — also byte-identical

`rust/apps/dsh-gpui/src/main.rs` changed, but the hunk headers and full diff show Browser storage/session ownership, workspace keying, and tests (`fleet58-to-candidate-main.diff`). Relevant row logic was re-read at exact candidate line numbers below rather than assumed.

## Row verdicts

### D1 — streaming Think row running-state propagation — PASS / FIXED PERSISTS

Oracle contract:

- `packages/client/ui-chat/src/client/chat/AssistantNodeView.tsx:54` passes `streaming={data.status === 'running'}`.
- `packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx:106` passes `running={streaming && i === last}` into `ReasoningRow`.
- `ReasoningRow.tsx:64-67,90,101` consumes the live flag for summary choice, state, preview, and header shimmer.

Exact candidate evidence:

- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:105-110` has `Row::Reasoning { running: bool }`.
- Production browser projection at `transcript.rs:589-604` emits `running: row.status == "running" && index + 1 == row.blocks.len()`.
- `browser.rs:1170-1175` maps `AssistantStatus::Running` to `"running"`; `u120d/assistant.rs:441-447` derives running as no settled/interrupted final node.
- Production shell uses browser rows at `main.rs:20013-20020`.
- `transcript.rs:1707-1727` passes `running` into `reasoning_row_model`; `reasoning.rs:134-140` switches latest-completed-paragraph vs first-line behavior on that flag.
- Candidate unit coverage at `transcript.rs:2280-2302` asserts trailing-only running while streaming and none after settlement.

Conclusion: fixed behavior persists at exact candidate.

### D2 — Think row shimmer, streaming clipping, sticky/body chrome — RESIDUAL FAIL

Improvements already present and re-verified:

- `reasoning.rs:246` suppresses ellipsis while running.
- `reasoning.rs:249-287` adds a shimmer-like overlay over the summary.
- `reasoning.rs:288-306` adds a 48px right-edge fade.
- `reasoning.rs:343-430` implements the expanded pinned/sticky header.

Remaining mechanical mismatches:

1. **Shimmer scope.** Oracle `DisclosureRow.tsx:114-117` wraps the complete header content in active `TextShimmer`; `ReasoningRow.tsx:70-75` marks the separator as shimmer decoration and nests summary text. Candidate `reasoning.rs:215-220` renders the `Think` title as plain static text and `reasoning.rs:223-230` renders the separator as a static colored dot; only the summary receives overlay animation at `reasoning.rs:249-287`.
2. **Shimmer mechanics.** Oracle `TextShimmer.module.css:34-77` uses a clipped decorative copy, `mask-image: linear-gradient(105deg, transparent 0%, black 40% 60%, transparent 100%)`, opposite transforms, `steps(48,end)`, 1.5s duration, and 0.3s delay; `:79-88` removes it for reduced motion. Candidate uses five 6%-wide horizontal alpha bands in a GPUI animation (`reasoning.rs:256-281`), with no 0.3s delay and no reduced-motion gate.
3. **Streaming fade.** Oracle `ReasoningRow.module.css:59-66` masks the text itself transparent over the final 48px and clips rather than ellipsizes. Candidate `reasoning.rs:288-306` paints an opaque `alias_bg_base` gradient overlay, which is background-dependent and not a text mask.
4. **Expanded body padding.** Oracle `ReasoningRow.module.css:73-76` uses `padding: 4px 0 4px calc(22px + delta)`. Candidate `reasoning.rs:343-347` applies only `.pl(px(22.0 + delta))`; no vertical padding exists.
5. **Closed compact-preview mounting.** Oracle constructs collapsed content and hides it through CSS when `data-preview` is absent (`ReasoningRow.tsx:68-77`, module css `:68-71`); candidate conditionally omits it on `model.preview` (`reasoning.rs:221`). This is secondary to the visual failures above.

Reproduction: stream a long reasoning block, then expand it. Oracle shimmers title/separator/summary with the masked sweep, fades text itself, and gives the body vertical padding; native does not.

Classification: residual; byte-identical to fleet58 at candidate, though it was partially fixed relative to pre-fleet58.

### D3 — nested Think disclosure reset across parent Turn folding — RESIDUAL FAIL

Oracle `ChatNodeSeat.tsx:122-131` creates a `disclosureReset` snapshot store per node and increments it when a process member becomes hidden/collapsing. Nested disclosures keyed off that context reset when the enclosing Turn folds.

Candidate:

- `main.rs:4660` and `main.rs:6295` still define/initialize `process_open_rows: RefCell<VecDeque<String>>`.
- `main.rs:20271-20299` manually toggles `reasoning:{seq}`, `tool:{seq}:{call_id}`, `group:{seq}`, and `turn:{seq}` keys with 128-entry eviction.
- `u126a/state.rs:96-158` contains a reset-capable disclosure model, but `disclosure-reset-grep.txt` shows `bind_disclosure`, `DisclosureState::new`, and `reset_to` only in that module/tests, not production shell wiring.

Reproduction unchanged: expand a Think row, fold and reopen its parent Turn; oracle resets nested disclosure, native retains stale open state.

### D5 — running status shimmer, tabular numerals, divider visibility — RESIDUAL FAIL

Oracle:

- `RunningStatus.tsx:41-44` always creates the divider element and wraps the label in active `TextShimmer`.
- `ChatView.module.css:237-245` makes the divider opaque only when the preceding visible row is output rather than user/input; `:249-264` defines color and reduced-motion-aware 160ms opacity transition.
- `ChatView.module.css:276-279` applies `font-variant-numeric: tabular-nums`.

Candidate `u126a/running.rs` is byte-identical to fleet58:

- `running.rs:65-73` always paints a static 0.5px `alias_border_l1` divider at `top(-4)`.
- `running.rs:74-84` renders whale plus plain text label; no shimmer wrapper.
- No tabular-numeral font feature or conditional opacity/transition exists.

### D6 — elapsed freeze while disconnected/paused — RESIDUAL FAIL

Oracle:

- `ChatFlow.tsx:34` computes disconnected/connecting.
- `ChatFlow.tsx:96-97` passes `paused={disconnected}`.
- `RunningStatus.tsx:27-32` does not start/continue the clock while paused, freezing the displayed value.

Candidate:

- `main.rs:20047-20052` constructs `Row::RunningStatus` with `now_ms: chrono::Utc::now().timestamp_millis()` and only `holding`; no paused/disconnected field exists.
- `main.rs:19592-19620` ticks once per second only while `session.snapshot().running`; it does not observe connection state.
- `u126a/running.rs:42-48` accepts no paused input.
- `main.rs:14547-14555` has disconnected state for a rail/update badge, but it is not connected to running status.

Reproduction: disconnect/reconnect transport mid-turn; oracle elapsed freezes, native continues wall-clock advancement on render/tick.

### D7 — animated running whale — RESIDUAL FAIL

Oracle `RunningWhaleTail.tsx:10-17` renders an animated mask span and static SVG fallback; `ChatView.module.css:302-316` chooses animated mask only when masks, no-preference motion, and non-forced-colors allow it.

Candidate:

- `running.rs:27-38` simply calls `img(RUNNING_WHALE_ASSET).size(...)`; no explicit element id/playback integration, reduced-motion branch, or SVG/static-vector selection exists.
- `RUNNING_WHALE_REST_PATH` at `running.rs:11` exactly matches oracle, but remains declaration-only.
- `running-whale-png-chunks.json` proves the asset is a real APNG (`acTL` once, `fcTL` 60 times, `fdAT` 59 times) and byte-identical to the oracle asset.
- Locked `gpui` is 0.2.2 (`rust/Cargo.lock:8073-8076`). Its image element requests animation frames only when a global id exists and `frame_count > 1` (`gpui-image-animation-excerpt.txt`, `img.rs:366-368`), and its decoder creates multiple frames only for GIF/animated WebP; PNG/APNG falls through catch-all single-frame `image::load_from_memory_with_format` (`img.rs:679-689`).

Thus oracle animates; native decodes/presents the APNG statically.

### D8 — presentation policy consumption — RESIDUAL FAIL

Oracle `presentation-policy.ts:8-23` defines mode, collapse timing, folded replies, foldCompletedTurns, grouping, live detail, and settled reasoning preview as one policy; `:95-109` derives it live from all three settings. `ChatNodeSeat.tsx:72-117` uses `foldCompletedTurns` and `foldedReplies` in process membership/visibility decisions.

Candidate:

- `main.rs:1270-1329` `completed_process_rows(rows, turns, session, open, locale)` has no mode/timing/folded-replies/policy input.
- `main.rs:20027-20033` invokes it with only rows, turn statuses, session key, manual open keys, and locale.
- Folding is hard-coded at `main.rs:1291-1324`: always-open terminal states plus manual keys; closed turns hide only Reasoning/Tool/Process. There is no reply-retention split, collapse timing, verbose/no-fold mode, or step-grouping policy.
- Settings are synchronized only into the settings row entity at `main.rs:7607-7628` and `main.rs:7730-7742`; they do not reach transcript folding.
- `transcript.rs:1718` hard-codes `settled_reasoning_preview=true`, so compact mode cannot suppress settled previews.

### D9 — Turn footer micro-transitions and shimmer primitive — RESIDUAL FAIL

Candidate:

- `u131b/controls.rs:524-557` implements `text_shimmer` as an opacity-animated duplicate-text overlay; the comment itself says GPUI lacks CSS masks and represents the 105° mask only through alpha. `text-shimmer-grep.txt` finds no production caller.
- Turn footer render at `u115a/transcript.rs:2187-2202` instantaneously rotates the chevron through a transformation and `transcript.rs:2225-2234` instantaneously hover-colors the row; no 100ms color/transform transition exists.

Oracle `TurnProcessNodeView.module.css:17,30-40,57-61` specifies 100ms color/chevron transitions with reduced-motion removal; `TextShimmer.module.css:34-88` owns the actual masked sweep.

## Passes re-verified at exact candidate

- **P1 paragraph/state preparation:** `reasoning.rs:22-102` mechanically mirrors `ReasoningRow.tsx:12-33`, including physical first lines, blank separators with horizontal whitespace, CRLF first-`LF` indexing, and non-empty trimmed candidates. `reasoning.rs:124-140` mirrors summary/preview/running-vs-settled selection. Tests at `reasoning.rs:446-490` cover streaming paragraph advance, `**` removal, signature hiding, and settled expansion.
- **P2 closed-turn label/duration decision:** `main.rs:1235-1256` chooses stopped/failed/worked/took and minimum one-second duration behavior as before.
- **P3 whale asset identity:** oracle and native PNG sha256 are both `0fd990d118113d19af7af4480f2b55d610b103451a08be6f7bf5a146823f8bd3`; `running.rs:11` exactly matches oracle `RunningWhaleTail.tsx:4` REST path.
- **P4 closed Turn numeric shaping:** `u115a/transcript.rs:983-1030` uses code font with `tnum` for numeric fragments and text font for prose.
- **P5 binary freshness:** hashes and sizes match exact fleet60 manifest.
- **P6 terminal always-open invariant:** `main.rs:1291-1295` includes Error, Aborted, and Interrupted.
- **P7 expanded Think sticky/pinned header:** `reasoning.rs:343-430` implements oracle sticky behavior with spacer, independent header layout, clip-top clamping, and paint-after-body ordering; test at `reasoning.rs:438-444` covers clamping.
- **P8 regression scan:** lane files unchanged since fleet58 except unrelated `main.rs` browser/workspace changes; no new lane defect identified.

## Fleet45 overlap classification

No fleet45 overlap is applicable: the fleet45 artifact set contains no `thinking-rows-residual` lane or defect inventory. Classification here is therefore against fleet58, the most recent complete baseline named by the task. All seven failing surfaces are residual relative to fleet58; none are new at d6e23593.

## Constraints observed

No product source edits; no commits/pushes/PRs; no branch switches; no cargo builds; no broad test suites; no dependency installs; no extra worktrees; no deletion outside this artifact directory; no binaries/node_modules/target/runtime payload copied into artifacts; runtime lock never acquired or stolen.
