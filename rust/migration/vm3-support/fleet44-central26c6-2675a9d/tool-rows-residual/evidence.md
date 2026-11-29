# tool-rows-residual validation evidence

- Lane: `tool-rows-residual`
- Candidate commit: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (`Fix central26 integration compile validation`, 2026-11-28T21:19:30-08:00)
- Central integration commit: `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence generated: 2026-11-29T05:35:19.387105Z
- Product source was not edited; no commit/push/PR; no cargo build, broad tests, dependency installs, or extra worktrees.

## Runtime freshness / serialization

Runtime launch was **blocked by serialization**, not by binary freshness. The required runtime driver `scripts/run_runtime.py` verified `/Users/devin/dsh-fleet44-runtime/dsh-gpui` against `/Users/devin/dsh-fleet44-runtime/build-manifest.json` and then waited for `/tmp/dsh44-runtime-lock` from 2026-11-29T05:29:07Z until 2026-11-29T05:35:19.387105Z. The lock remained owned by a continuous rotation of other fleet44 lanes (`right-sidebar-start-cards-residual`, `stop-click-cancel-residual`, `composer-submit-draft-paste`, `terminal-basic-lifecycle-residual`, `choose-workspace-picker`, `workspace-relaunch-autoselect`, and `streaming-autoscroll-residual`). This lane never acquired the lock, never stole it, and never launched a `dsh`/`dsh-gpui` process. The waiting driver was terminated before finalization, lane temp state was removed, and structured details are in `logs/runtime-blocked.json`. Accordingly there are no launch/screenshot interaction timestamps; the binary freshness evidence below is still exact. The manifest observed at validation start was:

```json
{
  "binaries": {
    "dsh": {
      "mtime": "2026-11-29T05:19:42.987199+00:00",
      "sha256": "a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53",
      "size": 59587392
    },
    "dsh-gpui": {
      "mtime": "2026-11-29T05:19:43.028807+00:00",
      "sha256": "da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8",
      "size": 57649424
    }
  },
  "built_at": "2026-11-29T05:19:43.209565+00:00",
  "candidate_commit": "2675a9da7b56bebc9de1c7531ad02a036ac1b2b1",
  "central_commit": "26c6a2164e6d1a6b3c4324738349bd3e89f5338b",
  "validation_head": "2675a9da7b56bebc9de1c7531ad02a036ac1b2b1"
}
```

Initial sha256 verification at 2026-11-29T05:29:07Z matched both binaries: `dsh` a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53 and `dsh-gpui` da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8.

## Exact static-validation commands

```sh
git -C /Users/devin/repos/deepseek-harness-gpui log -1 --format="%H %cI %s" 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
python3 scripts/extract_static.py
git -C /Users/devin/repos/deepseek-harness-gpui grep -n "transcriptView\|collapseTiming\|foldedReplies" 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 -- rust/apps/dsh-gpui/src/main.rs
git -C /Users/devin/repos/deepseek-harness-gpui grep -n "u115a::view\|ChatView" 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 -- rust/apps/dsh-gpui/src/main.rs
git -C /Users/devin/repos/deepseek-harness-gpui grep -n process_group 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 -- rust/apps/dsh-gpui/src/main.rs
```

All Rust line references are exact-commit `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:<path>` line numbers, not the mutable parent checkout. Line-numbered excerpts are in `static/`.

## Fleet40 defect revalidation

- **TOOLROWS-001 — FIXED.** The candidate now links dsh-client-ui-trajectory, projects central events into TrajectoryTable, exposes the Trajectory tab, and renders the table view. Oracle: `packages/client/ui-trajectory/src/client/index.ts:80-114`. Rust: `rust/apps/dsh-gpui/Cargo.toml:81; rust/apps/dsh-gpui/src/main.rs:9371-9385,19394-19400,19554-19561`. Evidence: `static/rust-trajectory-integration.txt`.
- **TOOLROWS-006 — FIXED.** single_file and auto-review rows now suppress base.body_raw exactly as the oracle does. Oracle: `packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:71-75`. Rust: `rust/crates/client/ui-tool/src/units/u127a/assembly.rs:143-160`. Evidence: `static/rust-tool-assembly.txt; static/oracle-generic-card.txt`.
- **TOOLROWS-007 — FIXED.** a failed terminal card now promotes an otherwise ok row to ToolRowState::Error. Oracle: `packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:55-59`. Rust: `rust/crates/client/ui-tool/src/units/u127a/assembly.rs:143-150`. Evidence: `static/rust-tool-assembly.txt; static/oracle-generic-card.txt`.

## Current defects

### 1. TOOLROWS-002 — Nested subcalls are still flattened and lose the oracle nested bordered container geometry.

- Severity: major
- Fleet40 classification: `residual`
- Surface: chat nested tool rows
- Oracle: `packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-100; ToolCallTree.module.css:5-11`
- Rust candidate: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:481-495 and 1790-1793`
- Reproduction: Open a session containing a run_code/PTC parent with nested dispatch calls. Oracle renders recursive ToolCallBranch children inside a 22px-margined, 8px-padded, left-bordered subCalls container. Rust emits parent/children as sibling rows and only adds depth*16px padding, with no border/container.
- Evidence: `static/rust-nested-tool-rows.txt; static/oracle-nested-tool-rows.txt`

### 2. TOOLROWS-003 — Reconstructed exact tool blocks still hard-code parent_call_id to None and sub_calls to empty, corrupting nested-call semantics.

- Severity: major
- Fleet40 classification: `residual`
- Surface: chat nested tool identity
- Oracle: `packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-100; packages/client/ui-tool/src/client/tool/models/tool-call-model.ts:396-405`
- Rust candidate: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1564-1600; browser.rs:330-361 and 1281-1313 preserve the data before transcript drops it`
- Reproduction: Inspect or render a nested relative-file call under a PTC parent. The BrowserToolCall projection carries parent_call_id/sub_calls, but exact_tool_block discards both, so downstream row logic treats every nested call as a root and cannot use the oracle parentCallId rules.
- Evidence: `static/rust-nested-tool-rows.txt; static/oracle-nested-tool-rows.txt`

### 3. TOOLROWS-004 — Collapsed rows still lack the oracle hover/focus down-chevron preview and hover color transition.

- Severity: major
- Fleet40 classification: `residual`
- Surface: generic tool row disclosure affordance
- Oracle: `packages/client/ui-primitives/src/DisclosureRow.tsx:74-84; DisclosureRow.module.css:35-50 and 80-102; packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:462-477`
- Rust candidate: `rust/crates/client/ui-tool/src/units/u127a/render.rs:1210-1229 and 1401-1435`
- Reproduction: Hover or keyboard-focus a collapsed expandable tool row. Oracle fades the business glyph out and a down chevron in while brightening the row. Rust always shows the business glyph unless already open and installs no hover style.
- Evidence: `static/rust-generic-tool-row.txt; static/oracle-generic-tool-row.txt`

### 4. TOOLROWS-005 — Rust still applies error/warning color to the whole row icon/title; oracle colors only the summary segment.

- Severity: major
- Fleet40 classification: `residual`
- Surface: tool row error/stopped state color
- Oracle: `packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:310-318; ToolRow.module.css:165-173`
- Rust candidate: `rust/crates/client/ui-tool/src/units/u127a/render.rs:1204-1229,1274,1354`
- Reproduction: Render a non-terminal isError=true result and an interrupted result. In oracle the business icon and title inherit normal row color while the summary is red/warning. In Rust row_color is red/warning and is passed to the header, glyph, title, and summary.
- Evidence: `static/rust-generic-tool-row.txt; static/oracle-generic-tool-row.txt`

### 5. TOOLROWS-008 — Expansion keys still include row seq, which changes when a running call receives its result, so manual expansion is lost.

- Severity: major
- Fleet40 classification: `residual`
- Surface: tool row expansion persistence
- Oracle: `packages/client/ui-chat/src/client/chat/use-disclosure.ts:11-35; packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-99`
- Rust candidate: `rust/apps/dsh-gpui/src/main.rs:19865-19887; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:481-483`
- Reproduction: Expand a running tool row, then allow its tool/result event to arrive. Row seq changes from call.time to result_seq, changing key tool:{seq}:{call_id}; the stored open key no longer matches and the row closes. Oracle disclosure identity is stable for the seat/call generation.
- Evidence: `static/rust-expansion-and-turn-control.txt; static/oracle-turn-control.txt`

### 6. TOOLROWS-009 — Rust still creates process chevrons/interaction without the oracle foldable+hasContent+alwaysOpen gate; stopped/error rows now have no control at all instead of a disabled always-open control.

- Severity: major
- Fleet40 classification: `residual/changed`
- Surface: whole-turn process disclosure
- Oracle: `packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx:14-20,37-59; ChatNodeSeat.tsx:99-114`
- Rust candidate: `rust/apps/dsh-gpui/src/main.rs:19865-19908; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2036-2113`
- Reproduction: Complete a simple no-tool response and compare the turn footer: oracle disables/no-chevrons it when there is no collapsible content, while Rust still makes every non-error completed row focusable/clickable with a chevron. For stopped/error turns, oracle keeps content always open with a disabled control; Rust removes disclosure chrome while the fold filter can still hide process rows.
- Evidence: `static/rust-expansion-and-turn-control.txt; static/oracle-turn-control.txt`

### 7. TOOLROWS-010 — The production GPUI transcript still bypasses the oracle process-group/activity-row composition entirely and does not consume transcriptView/collapseTiming/foldedReplies in rendering.

- Severity: critical
- Fleet40 classification: `new in this lane; related to fleet40 settings-appearance-effects D1-D3 and thinking-rows-oracle D8`
- Surface: process/activity group rows and work-detail presentation integration
- Oracle: `packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts:120-170; process-activity.ts:130-170; conversation-nodes/README.md:117-125,153-197,201-236`
- Rust candidate: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:539-543,768-775; rust/apps/dsh-gpui/src/main.rs:19587-19628; production-integration-grep.txt`
- Reproduction: Open any completed turn with adjacent reasoning/tool activity under desktop Standard default. Oracle emits process-group headers (category icon/title, disclosure, grouped members) according to the work-details mode. Rust explicitly uses the lossless path that “does not collapse tool calls into process summaries,” then only hides/reveals flat rows at whole-turn granularity. The main app contains no ChatView/process_group integration; transcriptView/collapseTiming/foldedReplies appear only in settings synchronization/persistence, not row projection.
- Evidence: `static/rust-process-group-production-gap.txt; static/oracle-process-group-rules.txt; static/production-integration-grep.txt`

### 8. TOOLROWS-011 — Rust does not reset manually expanded tool rows when their parent process folds; oracle advances the seat disclosure reset generation when process content hides.

- Severity: major
- Fleet40 classification: `new in this lane; related to fleet40 thinking-rows-oracle D3`
- Surface: inner tool disclosure reset when a Turn folds
- Oracle: `packages/client/ui-chat/src/client/conversation-nodes/README.md:110; packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx:115-130; use-disclosure.ts:11-35`
- Rust candidate: `rust/apps/dsh-gpui/src/main.rs:19603-19627 and 19865-19908`
- Reproduction: Expand a tool row inside a completed turn, collapse the whole-turn process control, reopen the turn, and inspect the same tool row. Oracle resets inner reasoning/tool disclosures while hidden; Rust retains tool:{seq}:{call_id} in process_open_rows because the turn toggle only adds/removes the turn key, so the inner row reopens still expanded.
- Evidence: `static/rust-expansion-and-turn-control.txt; static/oracle-turn-control.txt`

## Static pass matrix

- **tool variant icons — pass-static**. Rust variant classification and glyph names mechanically match oracle VARIANT_ICONS/TOOL_VARIANTS for bash/pwsh, read/read_image/web_fetch/inspect, search/grep/glob, write, edit/apply_patch, code, others. Oracle: `packages/client/ui-tool/src/client/tool/models/tool-call-model.ts:46-75; GenericToolCard.tsx:17-26`; Rust: `rust/crates/client/ui-tool/src/units/u127a/row.rs:80-105; render.rs:64-73`.
- **whole-turn elapsed duration basics — pass-static**. Minimum one-second display and suppression for stopped/error turns remain mirrored in completed_turn_rows. Oracle: `packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx:20-30`; Rust: `rust/apps/dsh-gpui/src/main.rs:1278-1295`.
- **terminal failure predicate inside expanded terminal card — pass-static**. Nonzero-exit or signaled settled terminal executions are failure-classified inside the expanded card in both implementations. Oracle: `packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts:91-99`; Rust: `rust/crates/client/ui-tool/src/units/u127a/render.rs:570-576`.

## Artifact hygiene

Evidence is limited to JSON, Markdown, line-numbered source excerpts, scripts, logs, and screenshots. No binaries, node_modules, payload caches, target directories, or runtime extraction trees are copied into the artifact directory. `/tmp/dsh44-tool-rows-runtime` is lane-owned temporary state and is removed/cleaned when runtime work finishes.
