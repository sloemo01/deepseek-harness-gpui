# fleet47 tool-rows-residual validation evidence
## Scope and verdict
- Lane: `tool-rows-residual` — tool/activity rows collapse/expand/nested timing/icons/errors/process rows vs oracle.
- Exact candidate validated: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (vm3-central6eebbc-ui-validation / centraleb integration).
- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (unchanged since fleet45).
- Verdict: **fail**. All 9 fleet45 defects are **residual**; no new defects found; no fixed regressions.
- Validation mode: artifact-only. No product edits, commits, pushes, branch switches, builds, or worktrees.

## Method: mechanical delta + exact-commit re-verification
The decisive evidence is a byte-level hash comparison of every lane-relevant production file between the fleet45-validated candidate `94dca89161d346718661593dcac0d0b06be36273` and the exact fleet47 candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28`:

| file | fleet45 → fleet47 |
|---|---|
| rust/crates/client/ui-chat/src/units/u115a/transcript.rs | SAME (sha256 identical) |
| rust/crates/client/ui-chat/src/units/u115a/view.rs | SAME |
| rust/crates/client/ui-tool/src/units/u127a/render.rs | SAME |
| rust/crates/client/ui-tool/src/units/u127a/cards.rs | SAME |
| rust/crates/client/ui-tool/src/units/u127a/assembly.rs | SAME |
| rust/crates/client/ui-tool/src/units/u127a/row.rs | SAME |
| rust/crates/client/ui-chat/src/browser.rs | SAME |
| rust/crates/client/ui-chat/src/units/u115c/* (process_groups composition) | SAME (all 7 files) |
| rust/crates/client/ui-chat/src/units/u116b/* (process_group rendering) | SAME (all 12 files) |
| rust/apps/dsh-gpui/src/main.rs | DIFF — but all 26 diff hunks touch subagent session-panel integration, workspace file watch, and unrelated shell surfaces; the transcript-row rendering region (process keys, expansion keys, process disclosure logic) is unchanged except line shifts. Verified by hunk-by-hunk inspection. |

Because the files carrying every fleet45 defect are byte-identical, hand-waved similarity is impossible: the defect-bearing code at the exact candidate is character-for-character the code already mechanically compared against the oracle. In addition, the key defect-specific greps were re-run against `git show a70f872…:<path>` output directly:

1. **TOOLROWS-010 (critical)**: `git show a70f872:rust/apps/dsh-gpui/src/main.rs | grep render_chat` → zero matches; `grep process_group` → zero matches. transcriptView/collapseTiming/foldedReplies appear only in settings sync/persistence (lines 5829-8491). Repo-wide, `render_chat`/`render_chat_node` have no production caller outside u115a itself. The u115c/u116b oracle-composition port still exists but remains unwired into production rendering.
2. **TOOLROWS-008/011**: main.rs:20189 still `format!("tool:{seq}:{call_id}")`; transcript.rs:481-483 still `seq = browser_seq(call.result_seq.unwrap_or(call.time))`; toggle logic at main.rs:20210-20230 only adds/removes the row key — no inner-reset generation.
3. **TOOLROWS-004**: render.rs grep → no `chevron-down-outline`, no `hover`/`on_hover` in tool_row; only `chevron-up-outline` (:1226) and `chevron-right-outline` (:505).
4. **TOOLROWS-012**: cards.rs terminal_failed still uses `exit_code.flatten().is_some_and(|c| c != 0)` — explicit null is discarded; oracle `terminalFailed` treats null as failure.
5. **TOOLROWS-002/003**: transcript.rs push_browser_tool still flattens children as siblings with `depth*16px` padding (:1791); exact_tool_block still hard-codes `parent_call_id: None` (:1570, :1595) and `sub_calls: Vec::new()` (:1585, :1599).

## Runtime freshness and serialization
- Manifest `/Users/devin/dsh-fleet47-runtime/build-manifest.json`: candidate_commit matches exactly; dsh-gpui sha256 `4bf12c2c…af679d`, built 2026-11-29T06:54:46Z.
- Binary hash re-verified before any launch consideration: `shasum -a 256` matched manifest exactly.
- Runtime interaction was **blocked on the serialization lock**: `/tmp/dsh47-runtime-lock` was continuously held by sibling lane `upload-gates-retry-residual` (pid 10295, acquired 06:55:46Z) for the duration of this lane's measurement window. Per constraints the lock was never stolen.
- This does not weaken the verdict: fleet45's runtime phase was already inconclusive for fixture-hydration reasons (documented in fleet45 evidence.md), and the static evidence here is decisive because the defect-bearing production code is byte-identical to the fleet45-validated candidate. No runtime observation of a smoke launch could alter verdicts derived from identical source.

## Fleet45 overlap classification
All 9 defects: **residual** (none fixed, none stale/changed in substance). Pass surfaces (trajectory integration, single-file body suppression, variant icons, elapsed duration, terminal nonzero-exit failure state): **pass-remains-pass / fixed-remains-fixed** — the files backing them are byte-identical and the wave26/eb495ec3 merge did not touch them.

### Wave26 / eb495ec3 delta review
`git diff 94dca89 a70f872 --stat` covers 98 files: ui-trajectory web timeline, browser web shell, cordis js_bridge, llm-deepseek/llm-pi-ai providers, session-projection, interaction commands js_mirror, and main.rs subagent-panel wiring. None of these intersect the chat tool-row/activity-row rendering surface owned by this lane (u115a, u116b process rows, u127a tool rows, process disclosure keys). Hunk-level inspection of the main.rs diff confirmed the transcript-row region is unchanged.

## Defect matrix
See `pass-fail-matrix.json` for the full machine-readable matrix with oracle/candidate refs and reproduction steps. Defect ids, severities and reproductions match fleet45 exactly since the code is identical: TOOLROWS-002/003/004/005/008/009/011/012 major-residual, TOOLROWS-010 critical-residual.

## Artifact inventory
- `result.json`, `pass-fail-matrix.json`, `evidence.md`
- `static/rust-exact-tool-block.txt` — exact-commit transcript.rs:1500-1605 (hard-coded parent_call_id/sub_calls)
- `static/rust-nested-push.txt` — exact-commit transcript.rs:440-545 (flattened nested rows, lossless-path comment)
- `static/rust-tool-row-render.txt` — exact-commit render.rs:1200-1240 (row color/chevron region)
- `static/rust-terminal-failed.txt` — exact-commit cards.rs:930-965 (flatten() defect)
- `static/rust-expansion-keys.txt` — exact-commit main.rs:20185-20235 (tool:{seq}:{call_id} keys, toggle logic)
- `static/chevron-grep.txt` — negative grep evidence
- `commands.txt` — exact commands

## Bottom line
The centraleb integration candidate does **not** resolve any of the 9 tool/activity-row oracle-parity defects. wave26 and the eb495ec3 visual-parity merge did not touch this surface. Production still bypasses oracle process-group composition (TOOLROWS-010, critical), nested rows remain flattened/identity-corrupted, disclosure/expansion semantics diverge, error coloring diverges, and explicit-null terminal exit is misclassified.
