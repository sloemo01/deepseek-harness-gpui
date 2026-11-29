# fleet56 thinking-rows-residual — evidence at exact candidate 71192adb

Lane: `thinking-rows-residual`. Candidate commit `71192adb8480ad4c6102f808a241edc620829e61`
("Align standalone system prompt and Plugins action presentation", 2026-11-29T04:54:52-0800).
Oracle: TypeScript repo `/Users/devin/repos/deepseek-harness` (ReasoningRow.tsx, DisclosureRow,
RunningStatus.tsx, presentation-policy.ts, ChatNodeSeat.tsx).

## Binary freshness

`/Users/devin/dsh-fleet56-runtime/build-manifest.json`: candidate_commit matches exactly,
built_at `2026-11-29T13:05:31.842708+00:00`, build_exit 0. sha256 of both
`/tmp/dshcentralrel-target/release/dsh` and `dsh-gpui` match the manifest exactly
(961d514e… / 965e8525…; verified 2026-11-29T13:07Z). **binary_built_at = 2026-11-29T13:05:31.842708+00:00.**

## Runtime status

Runtime GUI probe **blocked**: `/tmp/dsh56-runtime-lock` stayed owned by other fleet56 lanes
across the working window (observed `lane=memory-base-light pid=77480` at ~13:09Z, then
`lane=workspace-relaunch-autoselect-rpc pid=27899` at ~13:12Z). Lock never stolen; no process
launched; no stale binary used. Static evidence is decisive for every defect surface because
the relevant source files are either byte-identical to the fleet55 candidate (proven by blob
hash) or changed in fully inspected diffs.

## Inter-candidate blob comparison (973e2052 → 71192adb)

| file | state |
|---|---|
| u126a/running.rs | **IDENTICAL** |
| u131b/controls.rs | **IDENTICAL** |
| u115a/assistant.rs | **IDENTICAL** |
| u115a/view.rs | **IDENTICAL** |
| browser.rs | **IDENTICAL** |
| ui-core/chat/format.rs | **IDENTICAL** |
| u116b/reasoning.rs | CHANGED (disclosure/body parity work) |
| u115a/transcript.rs | CHANGED (QuestionReply copy interaction only) |
| apps/dsh-gpui/main.rs | CHANGED (QuestionReply copy feedback, remote-connection settings row, tests; no thinking-row logic) |

## Defect revalidation

### D1 — streaming Think row never enters running state — **RESIDUAL (fail)**
- `BrowserAssistantBlock::Reasoning` still carries only `text` (browser.rs:206-208, byte-identical).
- Production flat renderer `transcript.rs:1714` still hard-codes
  `reasoning_row_model(text, false, open, true)` — running bit dropped.
- `render_assistant_markdown` (u115a/assistant.rs:272, running-capable) still has **zero production
  callers**: `git grep` over rust/apps finds none; main.rs never imports `u115a::assistant`.
- Oracle: `AssistantMarkdown.tsx:106` passes `running={streaming && i === last}`.
- fleet55 overlap: residual, unchanged.

### D2 — Think row presentation — **PARTIALLY FIXED, still fail (residual components)**
Fixed since fleet55 (verified in exact candidate diff):
- Hover chevron-down affordance on collapsed rows (group_hover opacity swap, reasoning.rs:168-196) — oracle `DisclosureRow` parity.
- Delta-aware geometry: row `24+delta`, icon `14+delta`, body indent `pl(22+delta)`.
- Separator dot (2px, mx-8px, caption color) now matches oracle `.separator`.
- Expanded body now renders through the real u130c compact Markdown pipeline with copy/wrap toolbar
  labels instead of the local minimal markdown view; hover title color shift added.

Still residual:
1. **No shimmer animation anywhere**: no `text_shimmer` call; title is plain text; summary only
   flips to a static `alias_label_shimmer` color when `model.running` (unreachable via D1 anyway).
   Oracle wraps the summary in `<TextShimmer>` and passes `running` into `DisclosureRow`, whose
   chrome animates.
2. **Streaming clipping wrong**: candidate uses `.truncate()` (ellipsis) unconditionally; oracle
   `ReasoningRow.module.css` `.summary[data-streaming]` applies a 48px fade `mask-image` and
   `text-overflow: clip` while streaming.
3. Body vertical padding `4px 0` from oracle `.thinkBody` is absent (only `pl`).

### D3 — nested Think disclosure survives parent Turn folding — **RESIDUAL (fail)**
- main.rs diff between candidates touches nothing in disclosure handling; shell still uses manual
  `process_open_rows` keys (`{session}:turn:{control}`, `reasoning:{seq}`).
- Reset-capable state exists only inside u126a/state.rs **tests**; no production generation/reset
  equivalent to oracle `disclosureReset` (ChatNodeSeat.tsx:122-129 increments on member hide).

### D5 — running label shimmer/numerals/divider — **RESIDUAL (fail)**
- u126a/running.rs byte-identical to fleet55 candidate: no `text_shimmer`, no tabular numerals,
  divider `bg(p.alias_border_l1)` painted unconditionally inside the row.
- Oracle: RunningStatus.tsx + ChatView.module.css:218-279 conditional divider with opacity
  transition; TextShimmer sweep; tabular numerals.

### D6 — elapsed freeze while paused/disconnected — **RESIDUAL (fail)**
- main.rs:19795-19799 still pushes `Row::RunningStatus { now_ms: chrono::Utc::now()... }` —
  wall-clock every render. `holding` (slot invisible before actions row) is unrelated to the
  oracle paused freeze (ChatFlow.tsx:91-99). running.rs byte-identical, no paused parameter.

### D7 — animated running whale — **RESIDUAL (fail)**
- running.rs byte-identical: `img(RUNNING_WHALE_ASSET)` static single-frame PNG render;
  `RUNNING_WHALE_REST_PATH` still declaration-only. GPUI 0.2.2 image pipeline unchanged.

### D8 — presentation policy not consumed — **RESIDUAL (fail)**
- `completed_process_rows` (main.rs:1268-1327) unchanged: signature still `(rows, turns, session,
  open, locale)` with no mode/timing/folded-reply/policy input; settings values are read only to
  synchronize the settings row (main.rs:7549-7565). u115a/view.rs (oracle-like policy-aware unit)
  byte-identical and still callerless in production.

### D9 — Turn footer micro-transitions / shimmer primitive — **RESIDUAL (fail, minor)**
- u131b/controls.rs byte-identical: `text_shimmer` remains opacity-over-duplicate-text, and
  production reasoning/running rows don't use it at all; transcript.rs footer chevron logic not in
  the inter-candidate diff (only QuestionReply sections changed).

## Passes carried forward

- **P1** pure reasoning text/summary preparation: reasoning.rs pure helpers
  (`first_line`, `latest_completed_paragraph_first_line`, `reasoning_row_model`) still match oracle
  `ReasoningRow.tsx:12-33` / `reasoning-text.ts`; candidate added unit test
  `settled_reasoning_discloses_the_body_instead_of_the_preview` — pure logic unchanged in behavior.
- **P2/P4** elapsed fragments + closed-turn footer numeric shaping: ui-core/chat/format.rs
  byte-identical.
- **P3** whale asset present at `rust/crates/ui-prelude/assets/ui-chat/running-whale@2x.png`.
- **P5** fresh binary manifest + hashes verified (this candidate).
- **P6** terminal Error/Aborted/Interrupted turns remain `always_open` in production
  `completed_process_rows` (main.rs:1289-1293) — invariant preserved.

## Reproduction (unchanged from fleet55 where residual)

Stream a reasoning-capable turn in the native GPUI shell: the Think row summary never shimmers,
never receives running state (D1/D2); start any turn and observe the "Deep diving" row: static
text, static whale frame, unconditional divider, elapsed never freezing on disconnect (D5/D6/D7);
toggle Verbose/collapse-timing settings — transcript folding ignores them (D8); fold and reopen a
parent Turn — nested Think disclosure state persists instead of resetting (D3).
