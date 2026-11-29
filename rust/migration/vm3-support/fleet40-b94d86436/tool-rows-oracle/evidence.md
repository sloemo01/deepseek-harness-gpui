# tool-rows-oracle validation evidence

## Scope and provenance

- Lane: `tool-rows-oracle`
- Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite`)
- Central commit timestamp: `2026-11-28T19:33:28-08:00`
- Rust clone checkout HEAD observed: `57a22bc1c9747bb065bf72aa8a7435697f503641`; it is an ancestor of the central commit. No branch was switched. All Rust source evidence below was read with `git show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:<path>` and copied under `rust-src/` with original line numbers preserved.
- TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness`, HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`master`). Oracle files were copied under `oracle-src/` with original line numbers preserved.
- Validation timestamp: `2026-11-29T03:47:08Z` / `2026-11-28T19:47:08-0800`.
- Build manifest: `/Users/devin/dsh-fleet40-runtime/build-manifest.json` was absent at `2026-11-29T03:36Z`, `03:41Z`, and `03:45Z`. No runtime binary was launched, no GUI lock was taken, and no screenshots were captured. This is therefore a static oracle comparison; runtime residuals remain unverified rather than passed.

## Exact commands used

```sh
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/tool-rows-oracle
cat /Users/devin/dsh-fleet40-runtime/build-manifest.json   # absent at each poll
git -C /Users/devin/repos/deepseek-harness-gpui rev-parse HEAD
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
git -C /Users/devin/repos/deepseek-harness-gpui log -1 --format='%H %cI %s' b94d86436aaa20a324f00ddacd43788c1bc2ffb0
git -C /Users/devin/repos/deepseek-harness-gpui merge-base --is-ancestor 57a22bc1c9747bb065bf72aa8a7435697f503641 b94d86436aaa20a324f00ddacd43788c1bc2ffb0
git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:<source-file>
git -C /Users/devin/repos/deepseek-harness-gpui grep -n -i 'trajectory' b94d86436aaa20a324f00ddacd43788c1bc2ffb0 -- rust/apps/dsh-gpui
```

## Pass/fail matrix (static)

| Surface check | Result | Evidence |
|---|---:|---|
| Trajectory/activity ledger is reachable in the GPUI app | FAIL | Oracle registers a `conversation.view` entry with `id: 'trajectory'` at `packages/client/ui-trajectory/src/client/index.ts:80-114`. The GPUI binary target has no `dsh-client-ui-trajectory` dependency in `rust/apps/dsh-gpui/Cargo.toml:12-44`, and `git grep -i trajectory ... -- rust/apps/dsh-gpui` found no app integration. The Rust `ui-trajectory` crate exists, but the GPUI app cannot reach it. |
| Trajectory collapse model parity in the standalone Rust crate | PASS (static model only) | `rust/crates/client/ui-trajectory/src/units/u136b/model.rs:754-849` closely mirrors oracle `packages/client/ui-trajectory/src/client/TrajectoryTable.tsx:703-760`: contiguous assistant tool calls and nested subtool calls are folded, summaries carry `collapsedSummaryKind`, and running/error state derivation matches. This does not rescue the missing GPUI integration. |
| Nested tool/subtool structure in the chat transcript | FAIL | Oracle renders recursive children inside the parent's `.subCalls` container at `packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-100`; its CSS uses `margin: 4px 0 2px 22px`, `padding-left: 8px`, a 0.5px left border, and 4px gaps at `ToolCallTree.module.css:1-11`. Rust flattens the tree in `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:453-467` and merely applies `.pl(depth * 16px)` at `transcript.rs:1658-1662`; there is no oracle border/container geometry. |
| Nested tool identity preservation | FAIL | Oracle keeps `parentCallId` and recursive `subCalls` in the tool block model (`ToolCallTree.tsx:84-100`; `tool-call-model.ts:396-405` uses `parentCallId` to decide whether relative paths are openable). Rust reconstruction in `exact_tool_block` hard-codes `parent_call_id: None` and `sub_calls: Vec::new()` at `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1439-1455` and `1464-1469`, so nested calls are treated as roots by downstream row models. |
| Collapsed tool row disclosure affordance | FAIL | Oracle `DisclosureRow` replaces the business glyph with a down chevron on hover/focus and an up chevron while open: `packages/client/ui-primitives/src/DisclosureRow.tsx:74-83`, CSS hover reveal at `DisclosureRow.module.css:103-119`, row hover color at `DisclosureRow.module.css:42-50`. Rust generic `tool_row` chooses only chevron-up when open, otherwise always the business icon, at `rust/crates/client/ui-tool/src/units/u127a/render.rs:1224-1228`; the header wiring at `render.rs:1209-1430` has no matching hover chevron preview or hover color transition. |
| Error/stopped color ownership on tool rows | FAIL | Oracle applies error/warning color only to the summary text (`ToolRow.tsx:310-318`; `ToolRow.module.css:165-173`) while the icon/title inherit the normal tertiary/secondary row color. Rust computes a row-wide red/warning `row_color` at `rust/crates/client/ui-tool/src/units/u127a/render.rs:1203-1208` and applies it to the whole header/icon/title at `render.rs:1209-1228`, making failures visually over-colored versus the oracle. |
| Single-file tool expansion body | FAIL | Oracle suppresses raw arguments for single-file rows: `packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:71-75` passes `bodyRaw={singleFile || autoReview !== null ? null : model.bodyRaw}`. Rust `assemble_tool_row` always passes `base.body_raw` through at `rust/crates/client/ui-tool/src/units/u127a/assembly.rs:75-98` (especially lines 81 and 113). A successful single-file `read`/`write`/`edit` with no output/card can therefore expose an expandable raw-JSON IN body that the oracle does not expose. |
| Failed terminal exit state propagation | FAIL | Oracle promotes a nonzero/failed terminal card to row state `error` even when tool `isError` is false: `GenericToolCard.tsx:50-58`. Rust computes `terminal` but keeps `state: base.state` in `rust/crates/client/ui-tool/src/units/u127a/assembly.rs:85-98`; the available `terminal_failed` helper is not used for row state. Output tint/state/a11y diverge for failed commands. |
| Expansion state survives start→result settlement | FAIL | Rust keys disclosure state by `tool:{seq}:{call_id}` at `rust/apps/dsh-gpui/src/main.rs:17197-17218`, while row seq is `result_seq.unwrap_or(call.time)` at `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:453-458`; settlement changes the key and drops a manually opened row. Oracle disclosure state is bound to the stable chat seat/reset generation (`ChatNodeSeat.tsx:122-130`, `use-disclosure.ts:11-22`) and recursive rows are keyed by stable `callId` (`ToolCallTree.tsx:86-99`). |
| Whole-turn process disclosure chevron gating | FAIL | Oracle shows the chevron only when the control can collapse content: `packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx:20-48` (`canCollapse`, disabled state, conditional chevron). Rust creates process interaction state for every `Row::TurnStatus` at `rust/apps/dsh-gpui/src/main.rs:17197-17218` and renders a chevron whenever that interaction exists at `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1893-1909`, with no equivalent `hasContent`/`canCollapse` gate. |
| Whole-turn elapsed label basics | PASS (static) | Oracle uses `Math.max(1000, end-start)` and suppresses duration for stopped/error turns at `TurnProcessNodeView.tsx:20-31`; Rust mirrors this at `rust/apps/dsh-gpui/src/main.rs:723-744`. This does not cover interactive or visual verification. |
| Terminal failure predicate semantics | PASS (static only) | Oracle `terminal-card-model.ts:91-99` treats a settled nonzero exit or signal as failure; Rust `render.rs:570-576` uses the equivalent failure predicate to choose the error color inside the expanded terminal card. Collapsed-row state propagation remains a defect as noted above. |

## Defects for follow-up lanes

1. **No GPUI trajectory/activity ledger integration.** Reproduce by inspecting `rust/apps/dsh-gpui/Cargo.toml` and searching the app for trajectory integration; the oracle exposes the Trajectory conversation view. Runtime reproduction should open a session and attempt to select the Trajectory tab; static evidence predicts it is absent.
2. **Nested PTC/subtool rows are flattened and incorrectly indented.** Reproduce with a PTC/run_code call that dispatches nested calls: oracle shows a bordered nested container at 30px effective indentation; Rust shows flattened rows with 16px/level padding and no border/container.
3. **Nested call parent identity is discarded.** A nested relative file read/write can be treated as a root call because `parent_call_id` is hard-coded to `None`; nested expansion/data behavior is not oracle-equivalent.
4. **Generic tool rows lack the oracle hover/focus chevron disclosure preview and hover color behavior.** Hover a collapsed expandable row in oracle and Rust.
5. **Error/stopped tool rows color the whole header rather than only the summary.** Produce a tool result with `isError: true` or `error.code === 'interrupted'` and compare icon/title color.
6. **Single-file rows expose raw argument input in Rust.** Expand/collapse availability and expanded IN content for a successful single-file `read`/`write`/`edit` differ from oracle.
7. **Terminal failure does not propagate to row state in Rust.** Run a foreground bash command exiting nonzero; oracle marks row state error even when the tool result itself is not an execution error, Rust keeps `ok`.
8. **Rust expansion state is lost when a running call settles because the row key includes changing seq.** Open a running tool row, allow the result to arrive, and observe whether it remains expanded.
9. **Whole-turn process chevron/clickability is not gated by collapsible content.** Complete a no-tool/simple-answer turn and compare the oracle disabled/no-chevron control with Rust's always-interactive chevron.

## Notes / residuals

- The pure Rust trajectory fold/state model is a close static port, but because the GPUI executable has no integration it cannot be counted as product parity.
- No cargo builds, broad tests, dependency installs, worktrees, commits, or product-source edits were performed.
- Temporary evidence copies are confined to this artifact directory. No GUI lock or isolated runtime temp directory was created because no runtime binary was available.
- Since the build manifest never appeared during the validation window used for this lane, binary mtime/sha256, launch timestamps, and screenshot timestamps are intentionally blank/absent. Treat all pass rows as static-only and requiring fresh-binary confirmation later.
