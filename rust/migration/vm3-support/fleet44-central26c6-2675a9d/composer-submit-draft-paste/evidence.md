# composer-submit-draft-paste validation evidence

Lane: `composer-submit-draft-paste`  
Candidate/validation commit: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (`Fix central26 integration compile validation`, committer date `2026-11-28 21:19:30 -0800`)  
Central integration commit in manifest: `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`; candidate/validation head exact-match: `True`  
Fleet40 baseline compared: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, clean (`logs/commits.txt`)  
Rust source mode: exact `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:<path>` blobs; no mutable parent-checkout source was used.

## Freshness and constraints

- Runtime status: `completed`
- Binary manifest built at: `2026-11-29T05:19:43.209565+00:00`; binary SHA-256 verification: all true in `static-analysis.json` and `logs/binary-verification.log`.
- Launched `/Users/devin/dsh-fleet44-runtime/dsh-gpui` as pid `51927` at `2026-11-29T05:32:49.619557Z`.
- Runtime finished at `2026-11-29T05:33:03.764123Z`; screenshots/action timestamps are in `logs/runtime-actions.jsonl`.

Recorded hashes:

- `dsh`: `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53` (manifest match `True`)
- `dsh-gpui`: `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8` (manifest match `True`)

No product source was edited; no commit, push, PR, branch switch, cargo build, dependency install, extra worktree, binary copy, node_modules copy, payload-cache copy, or large runtime-state copy was made. Temporary runtime state is confined to `/tmp/dsh44-composer-submit-draft-paste-runtime` and removed by the runtime driver.

## Oracle contract evidence

Focused oracle commands (exact output in `logs/oracle-focused-tests.log`):

```sh
cd /Users/devin/repos/deepseek-harness
pnpm exec vitest run packages/client/ui-conversation/tests/input-matrix.client.spec.tsx --reporter=verbose
pnpm exec vitest run packages/client/ui-conversation/tests/input-bar.client.spec.tsx -t 'paste inside the typing merge window|collects clipboard files while preserving text|pasted path decorates' --reporter=verbose
```

Results: input matrix **16/16 passed**; focused paste/input-bar selection **3 passed, 147 skipped by `-t` filter**. These tests pin the ordinary send read-only/clear contract, busy Enter lock, rollback/drift failure behavior, mixed paste text preservation, paste undo boundary, and pasted path decoration.

Key oracle facts:

- `machine.ts:6-9`: ordinary messages stay in the read-only editor until Host acceptance; refusal/failure returns to editing unchanged.
- `machine.ts:205-216`: accepted default-sink submission emits `commit-draft` with `retainSuffixOf: null`; failure emits no commit.
- `facade.ts:801-814`: commit clears committed content and cuts undo history.
- `InputBar.tsx:162-172` + `ComposerContentEditable.tsx:34-42`: busy machine phases make the editor non-editable and bind `contentEditable=false`.
- `view-binding.ts:165-168`: paste is explicitly refused while `machineBusy` or locked.
- `runtime.ts:41-47,245-267`: pasted external text is placeholder-sanitized, inserted over the selection, and tagged as its own undo boundary.

Exact numbered excerpts are under `excerpts/`; the machine-generated comparison is `static-analysis.json`.

## Candidate findings at exact commit

### Fleet40 overlap classification

- fleet40 `composer-submit-draft-D1` (in-flight editable draft): **residual** — `ComposerInput` still has no editable/read-only/can-edit gate. Mutation sites remain at candidate `composer_view.rs` lines 200, 263, 272, 274, 279, 289, 311, 431, and 443.
- fleet40 `composer-submit-draft-D2` (clear conditional on byte-identical text): **residual** — `main.rs:13316` still says `if admitted && this.composer_draft_text(cx) == draft_text`.
- fleet40 `attachment-paste-drop-D2` is **changed/fixed only for the narrow clipboard image+text path** relevant here: `composer_view.rs:294-319` now emits `PasteImages` and still inserts `item.text()` in the same paste branch. Broader attachment validation belongs to the attachment lane.
- paste placeholder sanitizer omission: **newly identified in this fleet44 lane scope** (not listed in the fleet40 composer-submit-draft register).

## Defects

### composer-submit-draft-paste-D1 — In-flight composer draft remains editable instead of immutable/read-only (high)

- Fleet40 classification: **residual (fleet40 composer-submit-draft-D1)**
- Oracle evidence: `packages/client/ui-conversation/src/client/input/machine.ts:6-9`, `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:162-172`, `packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx:34-42`, `packages/client/ui-conversation/src/client/input/editor/view-binding.ts:165-168`, `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:315-330`
- Rust candidate evidence: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:170`, `rust/crates/ui-prelude/src/composer_view.rs:[200, 263, 272, 274, 279, 289, 311, 431, 443]`
- Reproduction: Start a text submission that remains awaiting Host admission. While Send is in the sending state, type characters, paste, delete, cut, undo, or use IME in the composer. Rust ComposerInput has no editable/read-only gate and applies those mutations; oracle contentEditable=false plus the paste busy gate rejects them.

### composer-submit-draft-paste-D2 — Accepted submission fails to clear the committed draft after any in-flight drift (high)

- Fleet40 classification: **residual (fleet40 composer-submit-draft-D2)**
- Oracle evidence: `packages/client/ui-conversation/src/client/input/machine.ts:205-216`, `packages/client/ui-conversation/src/client/input/facade.ts:801-814`, `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:159-170`
- Rust candidate evidence: `rust/apps/dsh-gpui/src/main.rs:13316`
- Reproduction: Submit "hello". Before Host acceptance append " world" (possible because of D1). When the Host accepts, Rust compares current text with the original and leaves "hello world" in the composer because it differs; oracle success emits commit-draft and clears the committed editor content.

### composer-submit-draft-paste-D3 — Integrated paste path does not strip reference placeholder codepoints (medium)

- Fleet40 classification: **new in fleet44 lane scope (not present in the fleet40 composer-submit-draft register)**
- Oracle evidence: `packages/client/ui-conversation/src/client/input/editor/runtime.ts:41-47`, `packages/client/ui-conversation/src/client/input/editor/runtime.ts:245-267`
- Rust candidate evidence: `rust/crates/ui-prelude/src/composer_view.rs:294-319`, `rust/crates/client/ui-core/src/composer/draft_state.rs:174`, `rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:22-25`, `rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:548-605`
- Reproduction: Paste text containing U+FFFC or any U+E100..U+E11D private-use reference placeholder into the composer. Oracle paste sanitizes those codepoints out; integrated Rust Draft::insert only normalizes line endings, so the placeholders remain visible/submittable. The migrated sanitizer exists in u121b but is bypassed by the integrated ComposerInput path.


## Pass/fail matrix

| Check | Static status | Fleet40 overlap | Runtime note |
|---|---:|---|---|
| in_flight_draft_is_immutable_read_only | fail | residual-fleet40-D1 | runtime inconclusive (fast admission beat synthetic drift); static exact-source fail is authoritative |
| accepted_message_clears_committed_draft | fail | residual-fleet40-D2 | runtime inconclusive for drifted clear; static exact-source fail is authoritative |
| failed_or_refused_submission_preserves_draft | pass | unchanged-pass-with-presentation-caveat | not runtime-exercised; static pass with presentation caveat |
| local_echo_registered_before_host_prompt | pass | unchanged-pass | not runtime-proven (session log flushed only metadata); static pass |
| one_in_flight_submission_and_enter_lock | pass | unchanged-pass | not runtime-exercised; static pass |
| successful_clear_cuts_undo_history | pass | unchanged-pass-with-D2-caveat | runtime corroborates exact-match clear only (04-unicode-after-submit); undo history static pass |
| paste_inserts_plain_text_over_selection_and_normalizes_line_endings | pass | pass | runtime pass: screenshot 02 shows pasted CRLF/CR probe as three lines |
| paste_is_one_undo_boundary | pass | pass | not runtime-exercised; static pass |
| mixed_image_and_text_paste_preserves_text | pass | fixed-fleet40-attachment-paste-drop-D2-for-image-plus-text-static | not runtime-exercised; static pass for the narrow image+text path |
| paste_strips_reference_placeholders | fail | newly-identified-at-fleet44 | runtime fail confirmed: screenshot 03 shows A<missing-glyph>B rather than sanitized AB |

## Runtime evidence

See `runtime-results.json` when present, `logs/runtime-actions.jsonl`, `logs/dsh-gpui.stdout.log`, `logs/dsh-gpui.stderr.log`, and `screenshots/`. The runtime driver (`runtime_validate.py`) verifies the manifest hash before launch, atomically acquires `/tmp/dsh44-runtime-lock`, writes its owner/pid inside the lock, holds the lock for the full interaction, kills its process tree, releases the lock, and deletes `/tmp/dsh44-composer-submit-draft-paste-runtime`.

Runtime completed at `2026-11-29T05:33:03.764123Z` under the shared lock. Direct runtime observations (`runtime-observations.json`):

- **Paste insertion pass:** `02-paste-line-endings.png` shows the CRLF/CR clipboard probe as three lines (`paste_alpha`, `paste_beta`, `paste_gamma`).
- **D3 runtime confirmation:** `03-unicode-before-submit.png` shows `A<missing-glyph>B` after pasting hex `41efbfbcee848042` (`A` + U+FFFC + U+E100 + `B`); the oracle would sanitize this to plain `AB` before insertion.
- **Narrow happy-path clear corroboration:** `04-unicode-after-submit.png` shows the composer empty after the unmodified probe was submitted.
- **D1/D2 runtime probe inconclusive:** the host admission/clear path was faster than the synthetic Enter+`DRIFT` probe, so `05/06` cannot distinguish in-flight mutation from post-clear typing. The static exact-source defects remain authoritative.

The session log contained only metadata at teardown (`runtime-session-summary.json`), so no runtime claim is made about user echo or failure preservation.

## Artifact map

- `static_compare.py`, `static-analysis.json`, `logs/static_compare.out` — exact mechanical comparison.
- `excerpts/*.txt` — small numbered oracle/candidate source excerpts.
- `logs/oracle-focused-tests.log` — focused oracle test evidence.
- `logs/binary-verification.log`, `build-manifest-copy.json` — freshness evidence.
- `fleet40-overlap.json` — mechanical baseline/candidate comparison for residual/changed classification.
- `runtime_validate.py`, `runtime-results.json`, `logs/runtime-actions.jsonl`, `screenshots/` — runtime evidence when the shared lock was acquired.
- `logs/commands.log`, `logs/commits.txt` — exact commands and commit state.

Report generated `2026-11-29T05:35:43.219490Z`.
