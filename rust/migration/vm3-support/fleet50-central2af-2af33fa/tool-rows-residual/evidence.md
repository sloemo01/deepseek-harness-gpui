# fleet50 tool-rows-residual validation evidence

## Scope and verdict

- Lane: `tool-rows-residual` — tool/activity rows collapse/expand, nested rows, timing, icons, errors, and process rows versus the TypeScript/React oracle.
- Exact candidate validated: `2af33fae601a4cfcadca2582fa313f4737286564` (`Keep browser resize observers safe across session navigation`, commit time `2026-11-29T00:37:51-08:00`).
- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, clean working tree.
- Verdict: **fail**. All 9 fleet45 defects are **residual**; 5 additional regressions are present at central2af. Total defects: **14**.
- Validation mode: evidence-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, extra worktrees, or deletion outside this artifact scope.

## Exact-candidate method, not copied fleet45 conclusions

The Rust candidate was read only with `git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>` through `extract_validate.py`. The oracle excerpts were read from the clean oracle checkout at the recorded HEAD. The mechanical hash comparison covers `dsh-gpui` main/Cargo, `browser.rs`, u115a transcript/view, u127a render/cards/assembly/row, ui-core process support, and all u115c/u116b process-composition/rendering files.

Central2af is **not** byte-identical to fleet48 in this lane:

- `rust/crates/client/ui-tool/src/units/u127a/assembly.rs` changed materially: the prior oracle-mapped composition for ask rows, AutoReviewDenied fallback, single-file raw-body suppression, and terminal failure promotion was removed.
- `rust/crates/client/ui-tool/src/units/u127a/render.rs` changed materially for activity timing: `text_shimmer` was removed from the tool-row title/summary.
- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs` changed only in unrelated turn-tail usage wiring in the diff inspected; the defect-bearing nested/exact-row/flat-render regions were re-extracted and remain present.
- `rust/crates/client/ui-chat/src/units/u115a/view.rs` and u116b files changed, but the production integration question remains decisive: exact `rust/apps/dsh-gpui/src/main.rs` still has zero `render_chat(`, zero `render_chat_node`, and zero `process_group` references. Repository-wide exact-commit grep finds those symbols only inside `u115a/view.rs` itself, not a production caller.
- Oracle-shaped model logic already exists under `u127d/rows.rs` for generic fallback, Bash, and ask rows (it is byte-identical to fleet48, not a central2af fix), but exact grep shows `generic_tool_row_spec`, `bash_row_model`, `ask_row_spec`, and `TOOLVIEW_REGISTRATIONS` have no production callers; `u127d/view.rs` is not exported, and production still calls u127a `render_assembled_tool_row` from `u115a/transcript.rs:1778`. Thus u127d remains migration evidence, not a user-visible fix. See `static/u127d-unwired-evidence.txt`.

See `static/lane-file-hash-comparison.json`, `static/fleet48-to-candidate-lane-diff.txt`, `static/fleet48-to-candidate-full-diff-stat.txt`, and `static/production-integration-grep.txt`.

## Exact-candidate mechanical checks

From `static/static-checks.json`:

- `production_render_chat_count`: 0
- `production_render_chat_node_count`: 0
- `production_process_group_mentions`: 0
- `transcriptView`: 4 mentions, `collapseTiming`: 3, `foldedReplies`: 3 — settings/persistence only, not process-group row rendering
- `nested_children_flattened_recursive`: true
- `nested_geometry_only_padding`: true
- `exact_tool_parent_none_count`: 2
- `exact_tool_subcalls_empty_count`: 2
- `generic_header_colors_whole_row`: true
- `generic_has_chevron_down_outline_in_tool_row`: false
- `generic_has_hover_in_tool_row`: false
- `tool_key_includes_seq`: true
- `tool_seq_uses_result_or_call_time`: true
- `turn_error_disclosure_removed`: true
- `turn_toggle_only_insert_remove`: true
- `terminal_null_exit_flattened_to_success`: true
- `terminal_failure_promoted`: false
- `single_file_body_raw_suppressed`: false
- `assembly_accepts_ask_inputs`: false
- `assembly_ask_question_hardcoded_none`: true
- `assembly_localizes_auto_review`: false
- `assembly_suppresses_specialized_cards_for_auto_review`: false
- `render_uses_text_shimmer`: false

## Runtime freshness / serialization

Runtime interaction is **blocked by the live sibling serialization lock**, but the lane verdict is still fail because the exact-source evidence is decisive.

- Required manifest: `/Users/devin/dsh-fleet50-runtime/build-manifest.json`
- Required runtime directory: `/Users/devin/dsh-fleet50-runtime`
- The manifest appeared during validation at `2026-11-29T08:52` local artifact time; exact candidate `2af33fae601a4cfcadca2582fa313f4737286564`, validation head, sha256 `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f`, and size `59251584` were verified at `2026-11-29T08:53:43Z`. See `logs/binary-verification.json`.
- Poll timestamps include `2026-11-29T08:41:21Z`, `08:42:32Z`, `08:43:26Z`, `08:43:41Z`, `08:45:15Z`, `08:45:29Z`, `08:47:32Z`, `08:49:15Z`, and `08:50:35Z` while static oracle comparison was performed.
- Binary build time: `2026-11-29T08:51:23.639205+00:00`.
- No fleet49-or-older binary was used.
- Runtime launch remained blocked because `/tmp/dsh50-runtime-lock` was held by live sibling lane `memory-payload-node-attribution`, pid `25604`, acquired `2026-11-29T08:53:28Z`; the process was still alive at `08:54:04Z`. The lock was not stolen. See `logs/runtime-lock-final.txt`.
- No `dsh`/GUI/app process was launched by this lane, so there are no launch time, screenshot time, or screenshots. Because no process was launched, this lane did not acquire `/tmp/dsh50-runtime-lock` and did not disturb sibling serialized runtime measurements.

A runtime smoke could not overturn the exact-source facts that production never invokes process-group composition and that the current u127a assembly/render code mechanically omits oracle behavior.

## Defect matrix summary

Full machine-readable detail, reproduction steps, oracle refs, candidate refs, and evidence paths are in `pass-fail-matrix.json`.

| id | severity | fleet45 overlap / fleet50 classification | surface | exact-candidate result |
|---|---:|---|---|---|
| TOOLROWS-002 | major | residual | nested tool rows | Children still recursive sibling rows with only `depth*16px` padding; no oracle bordered nested container. |
| TOOLROWS-003 | major | residual | nested tool identity | `parent_call_id: None` and empty `sub_calls` still hard-coded in exact blocks. |
| TOOLROWS-004 | major | residual | collapsed disclosure affordance | No hover down-chevron preview or hover transition in candidate tool rows. |
| TOOLROWS-005 | major | residual | error/stopped color | Error/warning color still applies to whole row icon/title rather than only summary. |
| TOOLROWS-008 | major | residual | expansion timing/persistence | `tool:{seq}:{call_id}` still uses mutable seq that changes on result arrival. |
| TOOLROWS-009 | major | residual | whole-turn process disclosure | No oracle foldable/hasContent/alwaysOpen production gate; error/stopped rows remove control instead of disabled always-open chrome. |
| TOOLROWS-010 | critical | residual | process/activity group integration | Production still bypasses process-group composition entirely: zero `render_chat`/`render_chat_node`/`process_group` in `main.rs`. |
| TOOLROWS-011 | major | residual | inner disclosure reset on fold | Turn toggle only inserts/removes the turn key; inner expanded keys persist. |
| TOOLROWS-012 | major | residual | explicit null terminal exit | `flatten()` still discards explicit null, misclassifying `[exit code: null]` as success. |
| TOOLROWS-013 | major | new regression since fleet48 | terminal nonzero/signal row state | Assembly no longer promotes terminal_failed nonzero/signal rows to Error; `state: base.state` is unconditional. |
| TOOLROWS-014 | major | new regression since fleet48 | single-file expansion body | Assembly now passes `body_raw: base.body_raw` unconditionally instead of suppressing raw args whenever a single-file path exists; fallback rows can expose raw input the oracle hides. |
| TOOLROWS-015 | major | new regression since fleet48 | AutoReviewDenied rows | Assembly ignores `auto_review_denial`, does not localize denial copy, and keeps raw args/output instead of the oracle rejection presentation. |
| TOOLROWS-016 | major | new regression since fleet48 | ask_user_question row | Assembly hard-codes `ask_question: None`; production actions hard-code `panel: None`, eliminating oracle question-row composition. |
| TOOLROWS-017 | minor | new regression since fleet48 | running shimmer timing | `text_shimmer` removed; title/summary are static `SharedString` while oracle animates running headers. |

## Pass surfaces

Four surfaces remain pass-shaped or partially pass-shaped:

1. Trajectory/activity ledger wiring remains present.
2. Tool variant icon mapping remains oracle-shaped.
3. Whole-turn elapsed-duration basics remain present in the flat production path.
4. Nonzero/signal terminal failure is still recognized by the `terminal_failed` predicate for terminal exit labeling, but this is only partial because row-state promotion regressed as TOOLROWS-013 and explicit-null remains TOOLROWS-012.

The two fleet45/fleet48 pass surfaces “single-file expansion body suppression” and “terminal-backed row failure-state promotion” are **no longer passes** at central2af; they are now defects TOOLROWS-014 and TOOLROWS-013 respectively.

## Key exact-candidate source references

- Nested flattening and depth-only geometry: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:439-494,1789-1791` (`static/rust-nested-push.txt`, `static/rust-assembly-current.txt`)
- Nested identity loss: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1552-1600` (`static/rust-exact-tool-block.txt`)
- Tool row header/color/chevron behavior: `rust/crates/client/ui-tool/src/units/u127a/render.rs:1147-1228,1346-1355` (`static/rust-tool-row-render.txt`, `static/rust-render-shimmer-removal.txt`)
- Expansion identity and toggles: `rust/apps/dsh-gpui/src/main.rs:19831-19871` (`static/rust-expansion-keys.txt`)
- Flat transcript production path: `rust/apps/dsh-gpui/src/main.rs:19553-19614,19978-19995` (`static/rust-process-group-unwired.txt`)
- Turn-process disclosure behavior: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2035-2105` (`static/rust-turn-process.txt`)
- Terminal explicit-null loss: `rust/crates/client/ui-tool/src/units/u127a/cards.rs:938-945` (`static/rust-terminal-failed.txt`)
- Current assembly regressions: `rust/crates/client/ui-tool/src/units/u127a/assembly.rs:18-99` (`static/rust-assembly-current.txt`)
- Production caller passes no file/url/inspect/panel actions: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1765-1777` (`static/rust-assembly-current.txt`)

## Artifact inventory

- `result.json` — structured lane verdict.
- `pass-fail-matrix.json` — machine-readable defects, passes, reproduction steps, oracle refs, candidate refs, classification.
- `extract_validate.py` — exact extraction/check script used for this lane.
- `make_outputs.py` — matrix/result generator.
- `static/static-checks.json` — exact-candidate mechanical booleans/counts.
- `static/lane-file-hash-comparison.json` — sha256 comparison across fleet45/fleet48/fleet50 for lane-relevant files.
- `static/rust-*.txt` — line-numbered exact-candidate source excerpts.
- `static/oracle-*.txt` — line-numbered oracle excerpts at oracle HEAD.
- `static/production-integration-grep.txt` — exact grep evidence for unwired process composition/settings-only mentions.
- `static/fleet48-to-candidate-*.txt` — central2af delta evidence.
- `logs/binary-verification.json` — exact fresh binary manifest/hash/mtime verification.
- `logs/runtime-polls.log` — runtime freshness polling and no-launch/no-lock evidence.
- `logs/extract-run.json`, `logs/extract-run.stderr` — extraction output.
- `commands.txt` — principal exact commands.
- `screenshots/` — intentionally empty because runtime was blocked before any launch.

## Bottom line

Central2af did not fix any fleet45 tool/activity-row defect. It preserves the critical production bypass of process/activity composition and all eight other residual row defects, while also regressing five oracle-mapped row behaviors in terminal/error composition, file-row expansion, AutoReviewDenied handling, ask-user-question rows, and running shimmer timing.
