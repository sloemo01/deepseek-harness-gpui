# fleet45 tool-rows-residual validation evidence
## Scope and verdict
- Lane: `tool-rows-residual`
- Exact candidate validated: `94dca89161d346718661593dcac0d0b06be36273`
- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Verdict: **fail**. Nine mechanically evidenced oracle-parity defects remain in the candidate. Runtime evidence is smoke/inconclusive only; it neither clears nor adds row defects.
- Validation mode: artifact-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, or extra worktrees.

## Freshness and runtime serialization
- Shared build manifest: `/Users/devin/dsh-fleet45-runtime/build-manifest.json`
- Runtime binary: `/Users/devin/dsh-fleet45-runtime/dsh-gpui`
- Binary built at: `2026-11-29T06:01:22.763363+00:00`
- Binary sha256: `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f` (`58362464` bytes); size and hash matched the manifest before launch.
- Verified at: `2026-11-29T06:12:09.933522Z`; lock acquired `2026-11-29T06:12:59.135884Z`; initial launch `2026-11-29T06:12:59.136216Z`; backend Ready `2026-11-29T06:13:20.890617Z`; first screenshot `2026-11-29T06:13:23.067761Z`; final screenshot `2026-11-29T06:18:30.575072Z`; lock released `2026-11-29T06:18:50.552851Z`.
- Lock discipline: acquired with `mkdir /tmp/dsh45-runtime-lock`, owner/pid written inside, never stolen, and released only after lane process termination. Another lane owns the lock after release, as expected.
- Runtime outcome: the exact fresh candidate binary launched and reached backend Ready. The offline session fixture did not become a usable selected transcript: first seeding used the noncanonical `/tmp` project key and produced an `Untitled`/blank transcript; correcting to canonical `/private/tmp` exposed a duplicate session-id project-key error, and after removing the duplicate in the lane temp root the app no longer surfaced a selectable workspace/session in the remaining serialized time. Screenshots `00` through `08` therefore document launch and blank/hero states only. This fixture failure is **not** claimed as a product defect and does not affect static defect verdicts.
- Temp cleanup: `/tmp/dsh45-tool-rows-runtime` was removed after copying small logs/screenshots. No binary, payload cache, node_modules tree, target directory, or large runtime state was copied into artifacts.

## Fleet44 overlap / candidate delta
- Fleet44 comparison candidate: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`.
- For the inspected production/tool-row surface, all relevant non-main files are byte-identical between fleet44 and fleet45; `main.rs` changed only with model-picker additions. Evidence: `static/relevant-file-hash-comparison.json` and `static/fleet44-to-candidate-main-diff.txt`.
- Verdicts were nevertheless rechecked against exact candidate source using `git show 94dca89161d346718661593dcac0d0b06be36273:<path>` through `scripts/extract_static.py`, not copied blindly from fleet44.
- Fleet44 correction: the terminal-failure pass was overbroad. Explicit `[exit code: null]` diverges and is new/uncovered defect `TOOLROWS-012`; focus wording in `TOOLROWS-004` was narrowed because no oracle keyboard-focus chevron rule was found.

## Defect matrix
### TOOLROWS-002 — major — residual
- Surface: chat nested tool rows
- Result: fail-static
- Finding: Nested subcalls are still flattened and lose the oracle nested bordered container geometry.
- Oracle authority: `packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-100; ToolCallTree.module.css:5-11`
- Candidate reference: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:481-495 and 1790-1793`
- Reproduction/comparison: Open a session containing a run_code/PTC parent with nested dispatch calls. Oracle renders recursive ToolCallBranch children inside a 22px-margined, 8px-padded, left-bordered subCalls container. Rust emits parent/children as sibling rows and only adds depth*16px padding, with no border/container.
- Evidence: `static/rust-nested-tool-rows.txt`, `static/oracle-nested-tool-rows.txt`

### TOOLROWS-003 — major — residual
- Surface: chat nested tool identity
- Result: fail-static
- Finding: Reconstructed exact tool blocks still hard-code parent_call_id to None and sub_calls to empty, corrupting nested-call semantics and nested-row model behavior.
- Oracle authority: `packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-100; packages/client/ui-tool/src/client/tool/models/tool-call-model.ts:396-405`
- Candidate reference: `rust/crates/client/ui-chat/src/browser.rs:333-361,1231-1310; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1564-1600`
- Reproduction/comparison: Inspect or render a nested relative-file call under a PTC parent. BrowserToolCall preserves parent_call_id/sub_calls, but exact_tool_block discards both. Rust card logic explicitly branches on parent_call_id (for example cards.rs:165,322,462,588,1150 and row.rs:617), so nested rows incorrectly behave as roots.
- Evidence: `static/rust-nested-tool-rows.txt`, `static/oracle-nested-tool-rows.txt`

### TOOLROWS-004 — major — residual/changed
- Surface: generic tool row disclosure affordance
- Result: fail-static
- Finding: Collapsed rows still lack the oracle hover down-chevron preview and hover color transition.
- Oracle authority: `packages/client/ui-primitives/src/DisclosureRow.tsx:43-52,74-84; DisclosureRow.module.css:35-50 and 80-102; packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:462-477`
- Candidate reference: `rust/crates/client/ui-tool/src/units/u127a/render.rs:1204-1229 and 1401-1435`
- Reproduction/comparison: Hover a collapsed expandable tool row. Oracle fades the business glyph out and a down chevron in while brightening the row. Rust always shows the business glyph unless already open and installs no hover style; exact-commit grep finds neither chevron-down-outline nor .hover in u127a/render.rs tool_row. Independent revalidation did not find an oracle keyboard-focus chevron rule, so fleet44 focus wording is narrowed rather than treated as a defect.
- Evidence: `static/rust-generic-tool-row.txt`, `static/oracle-generic-tool-row.txt`, `static/static-checks.json`

### TOOLROWS-005 — major — residual
- Surface: tool row error/stopped state color
- Result: fail-static
- Finding: Rust still applies error/warning color to the whole row icon/title; oracle colors only the summary segment.
- Oracle authority: `packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:310-318; ToolRow.module.css:165-173`
- Candidate reference: `rust/crates/client/ui-tool/src/units/u127a/render.rs:1204-1229,1274,1354`
- Reproduction/comparison: Render a non-terminal isError=true result and an interrupted result. In oracle the business icon and title inherit normal row color while the summary is red/warning. In Rust row_color is red/warning and is passed to the header, glyph, title inheritance, links, and summary.
- Evidence: `static/rust-generic-tool-row.txt`, `static/oracle-generic-tool-row.txt`

### TOOLROWS-008 — major — residual
- Surface: tool row expansion persistence
- Result: fail-static
- Finding: Expansion keys still include row seq, which changes when a running call receives its result, so manual expansion is lost.
- Oracle authority: `packages/client/ui-chat/src/client/chat/use-disclosure.ts:11-35; packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-99`
- Candidate reference: `rust/apps/dsh-gpui/src/main.rs:20031-20053; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:481-483`
- Reproduction/comparison: Expand a running tool row, then allow its tool/result event to arrive. Row seq changes from call.time to result_seq, changing key tool:{seq}:{call_id}; the stored open key no longer matches and the row closes. Oracle disclosure identity is stable for the seat/call generation.
- Evidence: `static/rust-expansion-and-turn-control.txt`, `static/oracle-turn-control.txt`, `static/rust-nested-tool-rows.txt`

### TOOLROWS-009 — major — residual
- Surface: whole-turn process disclosure
- Result: fail-static
- Finding: Rust still creates process chevrons/interaction without the oracle foldable+hasContent+alwaysOpen gate; stopped/error rows still remove the control instead of retaining a disabled always-open control.
- Oracle authority: `packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx:14-20,37-59; contract/turn-process.ts:48-58; ChatNodeSeat.tsx:55-71,99-114`
- Candidate reference: `rust/apps/dsh-gpui/src/main.rs:20031-20071; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2036-2113`
- Reproduction/comparison: Complete a simple no-tool response and compare the turn footer: oracle disables/no-chevrons it when there is no collapsible content, while Rust makes every non-error completed row focusable/clickable with a chevron. For stopped/error turns, oracle keeps content always open with a disabled control; Rust removes disclosure chrome while the fold filter can still hide process rows.
- Evidence: `static/rust-expansion-and-turn-control.txt`, `static/oracle-turn-control.txt`

### TOOLROWS-010 — critical — residual
- Surface: process/activity group rows and work-detail presentation integration
- Result: fail-static
- Finding: The production GPUI transcript still bypasses the oracle process-group/activity-row composition entirely and does not consume transcriptView/collapseTiming/foldedReplies in rendering.
- Oracle authority: `packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts:120-170; process-activity.ts:130-170; conversation-nodes/README.md:117-125,153-197,201-236`
- Candidate reference: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:539-543,768-775; rust/apps/dsh-gpui/src/main.rs:19729-19795; production grep has zero render_chat/process_group use`
- Reproduction/comparison: Open any completed turn with adjacent reasoning/tool activity under desktop Standard default. Oracle emits process-group headers (category icon/title, disclosure, grouped members) according to the work-details mode. Rust explicitly uses the lossless path that does not collapse tool calls into process summaries, then only hides/reveals flat rows at whole-turn granularity. The u115a render_chat/process_group implementation exists at view.rs:1810-1905, but exact-commit main.rs has zero render_chat invocations and zero process_group references; transcriptView/collapseTiming/foldedReplies appear only in settings synchronization/persistence paths.
- Evidence: `static/rust-process-group-production-gap.txt`, `static/oracle-process-group-rules.txt`, `static/production-integration-grep.txt`, `static/static-checks.json`

### TOOLROWS-011 — major — residual
- Surface: inner tool disclosure reset when a Turn folds
- Result: fail-static
- Finding: Rust does not reset manually expanded tool rows when their parent process folds; oracle advances the seat disclosure reset generation when process content hides.
- Oracle authority: `packages/client/ui-chat/src/client/conversation-nodes/README.md:110; packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx:115-130; use-disclosure.ts:11-35`
- Candidate reference: `rust/apps/dsh-gpui/src/main.rs:19763-19793 and 20055-20066`
- Reproduction/comparison: Expand a tool row inside a completed turn, collapse the whole-turn process control, reopen the turn, and inspect the same tool row. Oracle resets inner reasoning/tool disclosures while hidden; Rust retains tool:{seq}:{call_id} in process_open_rows because the turn toggle only adds/removes the turn key, so the inner row reopens still expanded.
- Evidence: `static/rust-expansion-and-turn-control.txt`, `static/oracle-turn-control.txt`

### TOOLROWS-012 — major — new; fleet44 terminal-failure pass was false-positive/overbroad
- Surface: terminal tool rows with explicit null exit status
- Result: fail-static
- Finding: Rust treats an explicitly missing exit code (`[exit code: null]`) as success, while the oracle classifies it as failure and shows the no-exit-code capsule.
- Oracle authority: `packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts:88-113,293-299`
- Candidate reference: `rust/crates/client/ui-tool/src/units/u127a/cards.rs:938-963,1175-1200,1280-1296; rust/crates/client/ui-tool/src/units/u127a/assembly.rs:142-150`
- Reproduction/comparison: Render a settled foreground bash/pwsh tool result whose output ends with `\n[exit code: null]` and whose tool result is not itself isError. Oracle parseExitStatus yields exitCode:null; terminalFailed evaluates true because null is neither undefined nor 0, so the row becomes error and terminalExitLabel returns noExitCode. Rust parses the same marker as Some(None), then terminal_failed calls .flatten(), discards the explicit-null state, returns false, and assembly leaves the row ToolRowState::Ok with no failure capsule.
- Evidence: `static/rust-tool-assembly.txt`, `static/oracle-generic-card.txt`, `static/static-checks.json`

## Passes / fixed-or-unchanged surfaces
- **trajectory/activity ledger integration** — pass-static / fixed-remains-fixed: dsh-client-ui-trajectory is linked, central events project into TrajectoryTable, the Trajectory tab is exposed, and production renders the table view. Oracle `packages/client/ui-trajectory/src/client/index.ts:80-114`; candidate `rust/apps/dsh-gpui/Cargo.toml:82; rust/apps/dsh-gpui/src/main.rs:300,5522-5523,9537-9544,19563-19564,19720-19727`.
- **single-file tool expansion body** — pass-static / fixed-remains-fixed: single_file and auto-review rows suppress base.body_raw as the oracle does. Oracle `packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:71-75`; candidate `rust/crates/client/ui-tool/src/units/u127a/assembly.rs:143-160`.
- **terminal-backed tool state** — pass-static-partial / fixed-remains-fixed: nonzero-exit or signaled terminal cards promote an otherwise ok row to ToolRowState::Error; the explicit null-exit case is not a pass and is tracked as TOOLROWS-012. Oracle `packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:55-59`; candidate `rust/crates/client/ui-tool/src/units/u127a/assembly.rs:142-150`.
- **tool variant icons** — pass-static / pass-remains-pass: variant classification and glyph names mechanically match oracle VARIANT_ICONS/TOOL_VARIANTS for bash/pwsh, read/read_image/web_fetch/inspect, search/grep/glob, write, edit/apply_patch, code, others. Oracle `packages/client/ui-tool/src/client/tool/models/tool-call-model.ts:46-75; GenericToolCard.tsx:17-26`; candidate `rust/crates/client/ui-tool/src/units/u127a/row.rs:80-105; render.rs:64-73`.
- **whole-turn elapsed duration basics** — pass-static / pass-remains-pass: minimum one-second display and suppression for stopped/error turns remain mirrored in completed_turn_rows. Oracle `packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx:20-30`; candidate `rust/apps/dsh-gpui/src/main.rs:1284-1301`.
- **terminal failure predicate inside expanded terminal card** — pass-static-partial / pass-remains-pass: nonzero-exit or signaled settled terminal executions are failure-classified inside the expanded card in both implementations; the explicit null-exit oracle case diverges and is tracked as TOOLROWS-012. Oracle `packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts:91-99`; candidate `rust/crates/client/ui-tool/src/units/u127a/cards.rs:938-946`.

## Artifact inventory
- `pass-fail-matrix.json`: machine-readable pass/fail matrix, oracle/candidate refs, fleet44 overlap, reproduction notes.
- `logs/runtime-summary.json`: machine-readable binary freshness, lock, launch, screenshot, cleanup, and runtime-inconclusive metadata.
- `logs/runtime-actions.jsonl`: exact timestamped GUI/process actions, coordinates, screenshot hashes, duplicate-key correction, termination, and lock release.
- `logs/binary-verification.json`: exact manifest hash/size verification before initial launch.
- `static/*.txt`, `static/*.json`: line-numbered exact-candidate and oracle excerpts plus mechanical checks.
- `screenshots/*.png`: launch/blank-session runtime evidence only; hashes in `logs/runtime-summary.json`.
- `commands.txt`: principal exact commands; high-frequency click coordinates and process IDs are in `runtime-actions.jsonl`.

## Bottom line
The integrated central028 candidate does **not** resolve the lane-critical tool/activity-row defects. Most importantly, production still bypasses oracle process-group composition (`TOOLROWS-010`), nested PTC rows remain flattened/identity-corrupted (`TOOLROWS-002/003`), disclosure and expansion semantics diverge (`TOOLROWS-004/008/009/011`), row status coloring diverges (`TOOLROWS-005`), and explicit null terminal exit is misclassified (`TOOLROWS-012`).
