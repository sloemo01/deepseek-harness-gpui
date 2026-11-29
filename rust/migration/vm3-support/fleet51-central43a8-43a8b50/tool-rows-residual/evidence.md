# fleet51 tool-rows-residual validation evidence

## Scope and verdict
- Lane: `tool-rows-residual`
- Exact candidate validated: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`
- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Verdict: **fail**. Thirteen mechanically evidenced oracle-parity defects are present at the exact candidate. No fleet45 defect revalidated as fixed; four additional regressions appeared in `u127a` assembly/rendering since fleet45.
- Validation mode: artifact-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, or extra worktrees.

## Freshness and runtime serialization
- Shared build manifest: `/Users/devin/dsh-fleet51-runtime/build-manifest.json`
- Manifest candidate match: `True`; manifest built at `2026-11-29T09:24:01.185045+00:00`.
- `dsh-gpui` binary: `/tmp/dshcentralrel-target/release/dsh-gpui`; sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`; size `59335840`; sha/size matched manifest: `True` / `True`.
- Binary verification time: `2026-11-29T09:24:50.782452+00:00`. Binary filesystem mtime observed: `2026-11-29T09:20:52.350630+00:00`; manifest recorded mtime: `2026-11-29T09:24:01.073174+00:00`.
- Runtime launch time: none. Screenshot time: none.
- Lock discipline: the lane attempted `mkdir /tmp/dsh51-runtime-lock` from about `2026-11-29T09:31:37Z` through `2026-11-29T09:38:27Z`; the lock was continuously owned by other fleet lanes (see `logs/runtime-actions.jsonl`). The lane never stole it, never launched a dsh/dsh-gpui process, terminated only its own waiters, and removed `/tmp/dsh51-tool-rows-runtime`.
- Runtime impact: none on verdicts. Every fail/pass decision below is a direct exact-commit mechanical comparison against the oracle and does not depend on runtime row hydration.

## Fleet45 comparison
- Fleet45 candidate: `94dca89161d346718661593dcac0d0b06be36273`.
- Relevant files are not byte-identical at 43a8; see `static/relevant-file-hash-comparison.json` and `static/fleet45-to-fleet51-relevant-diff-summary.txt`.
- `u127a/assembly.rs` shrank from 8041 to 4629 bytes and dropped the prior single-file suppression, terminal failure promotion, auto-review handling, and ask row assembly; `u127a/render.rs` dropped running text shimmer. Evidence: `static/fleet45-to-fleet51-tool-row-diff-excerpt.txt`.
- `main.rs`/`transcript.rs` changed process filtering: candidate now has manual bash-only grouping and always-open filtering for failed/stopped turns, but still does not use the oracle process-group projection/render pipeline.

## Defect matrix
### TOOLROWS-002 — major — residual
- Surface: chat nested tool rows
- Result: fail-static
- Finding: Nested subcalls are still flattened and lose the oracle nested bordered container geometry.
- Oracle authority: `packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-100; ToolCallTree.module.css:5-11`
- Candidate reference: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:440-495,1792`
- Reproduction/comparison: Open a session containing a run_code/PTC parent with nested dispatch calls. Oracle renders recursive ToolCallBranch children inside a margined, padded, left-bordered subCalls container. Rust emits parent/children as sibling rows and only adds depth*16px padding, with no border/container.
- Evidence: `static/rust-nested-tool-rows.txt`, `static/oracle-nested-tool-rows.txt`

### TOOLROWS-003 — major — residual
- Surface: chat nested tool identity
- Result: fail-static
- Finding: Reconstructed exact tool blocks still hard-code parent_call_id to None and sub_calls to empty, corrupting nested-call semantics and nested-row model behavior.
- Oracle authority: `packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-100; packages/client/ui-tool/src/client/tool/models/tool-call-model.ts:396-405`
- Candidate reference: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1553-1600`
- Reproduction/comparison: Inspect or render a nested relative-file call under a PTC parent. exact_tool_block discards parent_call_id/sub_calls at lines 1570/1585 and 1595/1599, so nested rows incorrectly behave as roots even though card logic branches on parent identity.
- Evidence: `static/rust-nested-tool-rows.txt`, `static/oracle-nested-tool-rows.txt`, `static/static-checks.json`

### TOOLROWS-004 — major — residual
- Surface: generic tool row disclosure affordance
- Result: fail-static
- Finding: Collapsed rows still lack the oracle hover down-chevron preview and hover color transition.
- Oracle authority: `packages/client/ui-primitives/src/DisclosureRow.tsx:43-84; DisclosureRow.module.css:35-50,80-102`
- Candidate reference: `rust/crates/client/ui-tool/src/units/u127a/render.rs:1203-1228,1401-1435`
- Reproduction/comparison: Hover a collapsed expandable tool row. Oracle fades the business glyph out and a down chevron in while brightening the row. Rust always shows the business glyph unless already open and exact-commit static analysis finds no chevron-down/group_hover/hover inside tool_row.
- Evidence: `static/rust-generic-tool-row.txt`, `static/oracle-generic-tool-row.txt`, `static/static-checks.json`

### TOOLROWS-005 — major — residual
- Surface: tool row error/stopped state color
- Result: fail-static
- Finding: Rust still applies error/warning color to the whole row icon/title; oracle colors only the summary segment.
- Oracle authority: `packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:310-318; ToolRow.module.css:165-173`
- Candidate reference: `rust/crates/client/ui-tool/src/units/u127a/render.rs:1203-1228,1274,1354`
- Reproduction/comparison: Render a non-terminal isError=true result and an interrupted result. In oracle the business icon and title inherit normal row color while the summary is red/warning. In Rust row_color is red/warning and is passed to the header, glyph, title inheritance, links, and summary.
- Evidence: `static/rust-generic-tool-row.txt`, `static/oracle-generic-tool-row.txt`

### TOOLROWS-008 — major — residual
- Surface: tool row expansion persistence
- Result: fail-static
- Finding: Expansion keys still include row seq, which changes when a running call receives its result, so manual expansion is lost.
- Oracle authority: `packages/client/ui-chat/src/client/chat/use-disclosure.ts:11-35; packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-99`
- Candidate reference: `rust/apps/dsh-gpui/src/main.rs:20044; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:482`
- Reproduction/comparison: Expand a running tool row, then allow its tool/result event to arrive. Row seq changes from call.time to result_seq, changing key tool:{seq}:{call_id}; the stored open key no longer matches and the row closes.
- Evidence: `static/rust-expansion-and-turn-control.txt`, `static/oracle-turn-control.txt`

### TOOLROWS-009 — major — residual/changed
- Surface: whole-turn process disclosure
- Result: fail-static
- Finding: Rust still creates process chevrons/interaction without the oracle foldable+hasContent+alwaysOpen gate; stopped/error rows still remove the control instead of retaining a disabled always-open control. Candidate 43a8 adds always-open content filtering for failed/stopped turns, but does not implement the oracle control semantics.
- Oracle authority: `packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx:14-20,37-59; contract/turn-process.ts:48-58; ChatNodeSeat.tsx:55-114`
- Candidate reference: `rust/apps/dsh-gpui/src/main.rs:1355-1420,20043-20070; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2063-2129`
- Reproduction/comparison: Complete a simple no-tool response and compare the turn footer: oracle disables/no-chevrons it when there is no collapsible content, while Rust makes every non-error completed row focusable/clickable with a chevron. For stopped/error turns, oracle keeps content always open with a disabled control; Rust force-opens the content but removes the disclosure chrome entirely.
- Evidence: `static/rust-expansion-and-turn-control.txt`, `static/oracle-turn-control.txt`

### TOOLROWS-010 — critical — residual/changed
- Surface: process/activity group rows and work-detail presentation integration
- Result: fail-static
- Finding: Production still does not consume the oracle ChatProjection/render_chat process-group composition or transcriptView/collapseTiming/foldedReplies in transcript rendering. Candidate 43a8 adds a manual bash-only grouping filter, but that is not the oracle membership/activity/presentation pipeline and leaves other tools, reasoning, live detail, settings modes, collapse timing, folded replies, and nested recursive activity wrong.
- Oracle authority: `packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts:120-170; process-activity.ts:136-170; conversation-nodes/README.md:115-151,210-236`
- Candidate reference: `rust/apps/dsh-gpui/src/main.rs:1355-1420,19784-19806,7717-7738; rust/crates/client/ui-chat/src/units/u115a/view.rs:1803-1892`
- Reproduction/comparison: Open a completed turn containing reasoning plus read/edit/bash/subagent activity under Desktop Standard. Oracle emits category process-group headers/member bodies according to transcriptView, collapseTiming, and foldedReplies. Rust invokes browser_rows_tail_within/merge_turn_tail_rows directly, has zero render_chat invocations and zero process_group references in main, and special-cases only rows named bash in completed_process_rows.
- Evidence: `static/rust-process-group-production-gap.txt`, `static/oracle-process-group-rules.txt`, `static/production-integration-grep.txt`, `static/static-checks.json`

### TOOLROWS-011 — major — residual
- Surface: inner tool disclosure reset when a Turn folds
- Result: fail-static
- Finding: Rust does not reset manually expanded tool rows when their parent process folds; oracle advances the seat disclosure reset generation when process content hides.
- Oracle authority: `packages/client/ui-chat/src/client/conversation-nodes/README.md:63,142; packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx:115-130; use-disclosure.ts:11-35`
- Candidate reference: `rust/apps/dsh-gpui/src/main.rs:20043-20070`
- Reproduction/comparison: Expand a tool row inside a completed turn, collapse the whole-turn process control, reopen the turn, and inspect the same tool row. Oracle resets inner reasoning/tool disclosures while hidden; Rust retains tool:{seq}:{call_id} in process_open_rows because the turn toggle only adds/removes the turn key.
- Evidence: `static/rust-expansion-and-turn-control.txt`, `static/oracle-turn-control.txt`

### TOOLROWS-012 — major — residual
- Surface: terminal tool rows with explicit null exit status
- Result: fail-static
- Finding: Rust treats an explicitly missing exit code ([exit code: null]) as success, while the oracle classifies it as failure and shows the no-exit-code capsule.
- Oracle authority: `packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts:96-113,293-299`
- Candidate reference: `rust/crates/client/ui-tool/src/units/u127a/cards.rs:938-963,1175-1200`
- Reproduction/comparison: Render a settled foreground bash/pwsh result whose output ends with newline [exit code: null] and whose tool result is not itself isError. Oracle parseExitStatus yields exitCode:null; terminalFailed is true because null is neither undefined nor 0, and terminalExitLabel returns noExitCode. Rust parses Some(None), then terminal_failed flatten() discards the explicit-null state and returns false.
- Evidence: `static/rust-tool-assembly.txt`, `static/oracle-generic-card.txt`, `static/static-checks.json`

### TOOLROWS-013 — major — new-regression-at-43a8; fleet45 pass regressed
- Surface: single-file tool raw-args suppression
- Result: fail-static
- Finding: assemble_tool_row now copies base.body_raw unconditionally; the fleet45 single-file/auto-review suppression is gone. Single-file rows whose specialized card cannot classify therefore expose raw args the oracle suppresses.
- Oracle authority: `packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:60-76`
- Candidate reference: `rust/crates/client/ui-tool/src/units/u127a/assembly.rs:75-98`
- Reproduction/comparison: Render a single-file read/write/edit-style row whose card projection is absent or malformed but file_path and args exist. Oracle passes bodyRaw=null whenever model.filePath is defined. Rust sets body_raw: base.body_raw at line 81 with no single_file branch.
- Evidence: `static/rust-tool-assembly.txt`, `static/oracle-generic-card.txt`, `static/fleet45-to-fleet51-tool-row-diff-excerpt.txt`

### TOOLROWS-014 — major — new-regression-at-43a8; fleet45 pass regressed
- Surface: terminal failure promotion to row error state
- Result: fail-static
- Finding: assembly no longer promotes an otherwise-ok terminal row to ToolRowState::Error when terminal_failed is true; state is copied directly from base.state.
- Oracle authority: `packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:55-59`
- Candidate reference: `rust/crates/client/ui-tool/src/units/u127a/assembly.rs:75-98; rust/crates/client/ui-tool/src/units/u127a/cards.rs:938-945`
- Reproduction/comparison: Render a foreground bash result with [exit code: 2] and tool isError=false. Oracle computes state=error when terminalFailed(terminal). Rust terminal card parsing recognizes nonzero failure, but assemble_tool_row has no terminal_failed reference and emits state: base.state at line 92, leaving the row state ok.
- Evidence: `static/rust-tool-assembly.txt`, `static/oracle-generic-card.txt`, `static/static-checks.json`, `static/fleet45-to-fleet51-tool-row-diff-excerpt.txt`

### TOOLROWS-015 — major — new-regression-at-43a8; fleet45 behavior regressed
- Surface: auto-review denial and ask-user-question row assembly
- Result: fail-static
- Finding: assembly dropped auto-review localization/fallback and ask_question row composition even though the base model still derives auto_review_denial and u127a still contains ask_question_row_model. Production native_tool_row renders through this assembly, so denied calls and question rows lose oracle output/card semantics.
- Oracle authority: `packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:41-53; GenericToolCard.tsx:47-76; toolviews/ask-question-row.tsx:349-375`
- Candidate reference: `rust/apps/dsh-gpui/src/main.rs:20192; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1767-1788; rust/crates/client/ui-tool/src/units/u127a/assembly.rs:19-98; row.rs:188,706; ask.rs:344`
- Reproduction/comparison: Render a tool result with auto-review denial metadata. Oracle forces the generic fallback, suppresses specialized cards/raw input, and replaces OUT/error copy with the localized rejection. Rust derives base.auto_review_denial in row.rs but assembly never reads it, emits base.output/error_summary, and sets ask_question: None. Render an ask_user_question row: oracle uses the question transcript card; Rust never calls the existing ask_question_row_model.
- Evidence: `static/rust-tool-assembly.txt`, `static/oracle-generic-card.txt`, `static/fleet45-to-fleet51-tool-row-diff-excerpt.txt`

### TOOLROWS-016 — minor — new-regression-at-43a8
- Surface: running tool-row shimmer/timing animation
- Result: fail-static
- Finding: candidate removed text_shimmer from running tool-row title/summary and now emits plain SharedString text, while oracle DisclosureRow wraps row content in TextShimmer active={running}.
- Oracle authority: `packages/client/ui-primitives/src/DisclosureRow.tsx:114-117; TextShimmer.tsx:37-62; packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:462-477`
- Candidate reference: `rust/crates/client/ui-tool/src/units/u127a/render.rs:1246,1274,1354`
- Reproduction/comparison: Open a running tool row. Oracle animates shimmer across title/summary while running. Rust computes running but never uses text_shimmer; static-checks render_has_running_text_shimmer is false.
- Evidence: `static/rust-running-shimmer.txt`, `static/oracle-running-shimmer.txt`, `static/fleet45-to-fleet51-tool-row-diff-excerpt.txt`, `static/static-checks.json`

## Passes / partial passes
### trajectory/activity ledger integration — pass-static
- dsh-client-ui-trajectory remains linked, central events project into TrajectoryTable, the Trajectory tab is exposed, and production renders the table view.
- Oracle authority: `packages/client/ui-trajectory/src/client/index.ts:80-114`
- Candidate reference: `rust/apps/dsh-gpui/Cargo.toml:78; rust/apps/dsh-gpui/src/main.rs:5304,9781-9820,19594-19595,19767-19773`
- Evidence: `static/static-checks.json`

### tool variant icons — pass-static
- variant classification and glyph names mechanically match oracle VARIANT_ICONS/TOOL_VARIANTS for bash/pwsh, read/read_image/web_fetch/inspect, search/grep/glob, write, edit/apply_patch, code, and others.
- Oracle authority: `packages/client/ui-tool/src/client/tool/models/tool-call-model.ts:46-75; GenericToolCard.tsx:17-26`
- Candidate reference: `rust/crates/client/ui-tool/src/units/u127a/row.rs:81-96; render.rs:63-73`
- Evidence: `static/rust-tool-icons.txt`, `static/oracle-tool-icons.txt`

### whole-turn elapsed duration basics — pass-static
- minimum one-second display and suppression for stopped/error turns remain mirrored in completed_turn_rows.
- Oracle authority: `packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx:22-30`
- Candidate reference: `rust/apps/dsh-gpui/src/main.rs:1324-1331`
- Evidence: `static/rust-expansion-and-turn-control.txt`, `static/oracle-turn-control.txt`

### terminal nonzero/signal exit capsule inside expanded terminal card — pass-static-partial
- nonzero-exit or signaled settled terminal executions are still failure-classified by terminal_failed and receive terminal_exit_label; explicit null remains wrong (TOOLROWS-012), and row-state promotion regressed (TOOLROWS-014).
- Oracle authority: `packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts:96-113`
- Candidate reference: `rust/crates/client/ui-tool/src/units/u127a/cards.rs:938-963`
- Evidence: `static/rust-tool-assembly.txt`, `static/oracle-generic-card.txt`

### row click/keyboard expansion basics — pass-static
- expandable rows expose click plus Enter/Space toggling in the candidate, matching the basic oracle disclosure interaction; hover/identity/reset behavior remains defective separately.
- Oracle authority: `packages/client/ui-primitives/src/DisclosureRow.tsx:64-98`
- Candidate reference: `rust/crates/client/ui-tool/src/units/u127a/render.rs:1401-1433`
- Evidence: `static/rust-generic-tool-row.txt`, `static/oracle-generic-tool-row.txt`

## Artifact discipline
- Artifacts contain only JSON, logs, small source excerpts, scripts, and diff excerpts. No binaries, node_modules, payload caches, target directories, `.tmp` extraction trees, or large runtime state were copied. The lane temp root `/tmp/dsh51-tool-rows-runtime` was removed.
- Machine-readable matrix: `pass-fail-matrix.json`. Static extraction checks: `static/static-checks.json`. Exact principal commands: `commands.txt`.
- Evidence generated: `2026-11-29T09:41:52.214892Z`.
