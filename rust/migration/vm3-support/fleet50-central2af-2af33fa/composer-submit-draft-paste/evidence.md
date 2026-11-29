# composer-submit-draft-paste validation evidence

Lane: `composer-submit-draft-paste`  
Exact candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (`git cat-file` = `commit`; subject `Keep browser resize observers safe across session navigation`; parent `e624e1da6d101c4751744d1e4449d404f885d935`).  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Rust source mode: exact `git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>` blobs only. No product source was edited and no branch was switched.

## Runtime freshness and serialization


The fresh fleet50 manifest appeared after the initial static-analysis polling period. `binary-verification.json` records the final exact verification and embeds the pre-launch check performed by `runtime_validate.py`:

- Manifest candidate commit `2af33fae601a4cfcadca2582fa313f4737286564` matches the required candidate: `True`.
- `dsh` sha256 `d2f7da81d0f264f50e8178990d841dba2b2f0a37f4696bedb2e5aa564042a370` matches manifest: `True`; size match `True`; mtime `2026-11-29T08:54:13.434853Z` matches manifest: `True`.
- `dsh-gpui` sha256 `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f` matches manifest: `True`; size match `True`; mtime `2026-11-29T08:54:13.474275Z` matches manifest: `True`.
- Binary build time: `2026-11-29T08:54:13.563823+00:00`.

Runtime was performed under the mandatory shared lock:

- Lock `/tmp/dsh50-runtime-lock` acquired: `True`; owner/pid were written by `runtime_validate.py` and removed after process-tree cleanup.
- Launch time: `2026-11-29T09:02:03.536135Z`; first screenshot `2026-11-29T09:02:05.806724Z`; last screenshot `2026-11-29T09:02:16.724145Z`; count `7`.
- Freeze probe durable submitted text was exactly `FLEET50 freeze probe` without the post-Enter drift keystrokes. In `screenshots/05-freeze-180ms.png` and `06-freeze-1580ms.png`, the transcript bubble contains that exact sent text while the composer visibly contains `FLEET50 freeze probedrift`. The isolated profile had no model credential and the turn is marked Failed, so preserving the original draft is expected; accepting the post-Enter `drift` suffix into that draft is not. This directly corroborates D1's immutable-in-flight violation.
- Unicode placeholder and line-ending paste screenshots are inconclusive because the hero-composer paste did not become visible and no unicode user message was submitted. That is a probe/focus limitation, not evidence of sanitization. Exact static evidence below is authoritative for D3 and line-ending normalization. A workspace/file picker panel visible in the freeze screenshots is visual noise and is another reason the paste screenshots are treated cautiously.
- Machine-readable runtime details: `runtime-results.json`, `logs/runtime-actions.jsonl`, `logs/dsh-gpui.stdout.log`, `logs/dsh-gpui.stderr.log`; isolated temp profile was deleted by the probe.

The fail conclusions below rest on exact-source static defects plus the runtime probe where noted.

## Oracle contract evidence

Focused oracle checks were rerun at the oracle HEAD:

```sh
cd /Users/devin/repos/deepseek-harness
pnpm exec vitest run packages/client/ui-conversation/tests/input-matrix.client.spec.tsx --reporter=verbose
pnpm exec vitest run packages/client/ui-conversation/tests/input-bar.client.spec.tsx -t paste --reporter=verbose
```

Results: input matrix **16/16 passed** (`oracle-input-matrix.log`); paste-filtered input-bar run **8 passed, 142 skipped by filter, file passed** (`oracle-input-bar-paste.log`).

Key oracle facts, with numbered excerpts under `excerpts/`:

- `machine.ts:6-9`: claimed commands and ordinary messages occupy one frozen in-flight slot; the message stays read-only until Host acceptance.
- `machine.ts:138-153`: busy phases reject Enter; claimed commands enter `submitting`, slash adjudication enters `adjudicating`, ordinary messages enter `sending`.
- `machine.ts:185-216`: command success emits commit-draft, command failure returns to claim/editing; ordinary acceptance emits commit-draft, refusal/failure does not.
- `facade.ts:801-814`: commit-draft clears committed content and cuts undo history.
- `facade.ts:911-950`: command submission serializes accepted attachments, executes the claim, and preserves draft/attachments on serialization, transport, or handler failure.
- `InputBar.tsx:162-171` plus `ComposerContentEditable.tsx:34-42`: machine-busy means `editable=false`/`contentEditable=false`.
- `view-binding.ts:165-168`: paste is refused while machine-busy or locked.
- `runtime.ts:41-47,245-267`: pasted/external text strips U+FFFC and U+E100..U+E11D, inserts over the selection, and forms an independent undo boundary.
- `keymap.ts:342-358` and test `input-bar.client.spec.tsx:611-627`: mixed file/image+text paste routes files to intake and still inserts text.
- `contract/views.ts:18-21`, `stores.ts:18-55`, `DefaultConversationViews.tsx:7-30`, `facade.ts:336-348,721-731`: drafts are per-Session semantic documents mirrored to `dsh.conversation.<sessionId>` and survive switches/reloads.

## Exact-candidate mechanical comparison

`static-analysis.json` records source hashes, exact pattern lines, and negative checks. Important mechanical facts:

- `rust/crates/ui-prelude/src/composer_view.rs` contains **no occurrence of `editable`**, no `ClipboardEntry`/`.entries()`, and no `PasteImages` event.
- `rust/apps/dsh-gpui/src/main.rs` contains no `InputFacade`, no `execute_claimed_command`, and no use of the converted conversation draft store/guard.
- `input_bar.rs:159-166` does derive `machine_busy` and `editable=false`, and `input_bar.rs:620` publishes that to `can_submit`; however `can_submit` is consulted only for Enter submission. It is not a document editability gate.
- `main.rs:13497` still clears an accepted ordinary submission only when current draft text exactly equals the original submitted string.
- `u121b/runtime.rs:22-25` has the correct placeholder sanitizer and `u121b/runtime.rs:597-604` has a sanitizing paste method, but the live GPUI composer uses `ComposerInput`/`Draft`, not that runtime.
- Relative to fleet48 candidate `95f4830e7a686e3877023d3e25579d64674e42f2`, lane files `main.rs`, `input_bar.rs`, `input_facade.rs`, and `composer_view.rs` changed; `draft_state.rs`, `u121b/runtime.rs`, and `u125a/stores.rs` are hash-identical. See `logs/fleet48-to-candidate-lane-files.diffstat`.

## Defects at exact candidate

### D1 — residual: in-flight composer remains mutable; busy state gates only Enter, not editing/paste

Oracle refs: `machine.ts:6-9,131-153`; `InputBar.tsx:162-171`; `ComposerContentEditable.tsx:34-42`; `view-binding.ts:165-168`; tests `input-matrix.client.spec.tsx:315-330`.  
Candidate refs: `input_bar.rs:159-166,438-440,545-550,619-621`; `composer_view.rs:21-34,171-205,312-332`; `main.rs:18811-18817`.

`InputBar` computes `editable` correctly, but the actual document type has no editable/read-only state. Delete/backspace (`composer_view.rs:171-173`), undo/redo (`179-189`), cut (`191-199`), paste (`203-205`), newline insertion (`108-110`), platform text replacement (`312-320`), and IME marking (`323-332`) mutate `Draft` directly. Since focus remains in the composer after submission, the user can mutate the supposedly immutable in-flight text. Paste also lacks the oracle's explicit machineBusy/locked refusal.

Reproduction: submit an ordinary message, keep focus in the composer, then type/paste/delete/cut/undo/use IME before Host acceptance. Oracle contenteditable is false and paste is refused; candidate mutates the draft. For commands the candidate is worse: the direct command path never enters a busy submitting phase at all (D4).

Runtime corroboration: the freeze probe submitted exactly `FLEET50 freeze probe` (durable session log), while `screenshots/05-freeze-180ms.png` and `06-freeze-1580ms.png` show the composer containing `FLEET50 freeze probedrift` after settlement. Because the credential-less turn failed, preserving the original draft is expected; accepting the post-Enter `drift` suffix is the immutable-in-flight violation.

### D2 — residual for ordinary messages: accepted clear still depends on exact current-draft equality

Oracle refs: `machine.ts:205-216`; `facade.ts:801-814`; test `input-matrix.client.spec.tsx:159-170`.  
Candidate ref: `main.rs:13494-13505`.

The candidate clears only under:

```rust
if admitted && this.composer_draft_text(cx) == draft_text
```

If the in-flight drift enabled by D1 changes even one byte, acceptance skips the clear and the already-sent text remains in the composer. Oracle acceptance emits commit-draft and clears committed content/history. The old command-side exact-equality clear from fleet45/48 is no longer present; that aspect is stale/changed because the command path regressed differently (D4), but D2 remains residual for ordinary submissions.

### D3 — residual: paste does not strip reference placeholder codepoints

Oracle refs: `runtime.ts:41-47,245-267`.  
Candidate refs: `composer_view.rs:203-206`; `draft_state.rs:173-178`; contrast `u121b/runtime.rs:22-25,597-604`.

Live paste reads `item.text()` and calls `Draft.insert`; `Draft.insert` only normalizes CRLF/CR to LF. It does not strip U+FFFC or U+E100..U+E11D. The correct sanitizer exists in the unintegrated u121b rich-document runtime. Additionally, the candidate's unintegrated `input_facade.rs:1159-1172` paste wrapper itself calls `replace_text` with normalized but unsanitized text rather than the sanitizing `document.paste` method.

Reproduction: paste `A<U+FFFC><U+E100>B` (hex `41 efbfbc ee8480 42`). Oracle inserts `AB`; candidate leaves the placeholder codepoints in the draft.

### D4 — new/changed regression: claimed-command transaction clears before outcome and loses failure recovery

Oracle refs: `machine.ts:138-145,185-203`; `facade.ts:911-950`; tests `input-matrix.client.spec.tsx:332-355`.  
Candidate refs: `main.rs:5006-5058,12116-12136`; `session.rs:650-670`.

At fleet48 there was an `execute_claimed_command` transaction. At exact candidate it is gone. The composer submit handler canonicalizes a recognized bare/input command and calls `execute_command_line(line, true, cx)`. That function immediately replaces the editor with `Draft::new("")` at `main.rs:12120-12125`, then awaits `session.command(line)`. The error arm at `12128-12135` only publishes `runtime.error`; it cannot restore the draft or claim because both were already discarded.

Additional consequences:

- `session.command()` returns `RemoteResult<bool>` (`session.rs:650-670`), but `execute_command_line` handles only `Err`; `Ok(false)` is silently treated as success after the draft has already been cleared.
- The composer path uses `command()` rather than `command_with_attachments()`, so claim-accepted draft attachments are never serialized into `commands/execute`.
- There is no `InputPhase::Submitting` transaction, so the frozen-slot/read-only oracle behavior is absent for commands.

Reproduction: submit `/goal test`. The draft disappears before the Host command settles. Force a transport/handler failure or unknown-command `Ok(false)`: candidate leaves an empty composer (and at most a runtime error), whereas oracle preserves/restores the draft and claim for correction and clears only after success.

### D5 — new regression: clipboard image/file payload is dropped on paste

Oracle refs: `keymap.ts:342-358`; `file-intake.ts:21-33`; test `input-bar.client.spec.tsx:611-627`.  
Candidate refs: `composer_view.rs:203-206`; `input_bar.rs:555-581`; regression diffs `logs/composer-view-fleet48-to-candidate.diff` and `logs/inputbar-paste-removal-fleet48-to-candidate.diff.txt`.

Fleet48's paste branch enumerated `ClipboardEntry::Image`, emitted `PasteImages`, and `InputBar` converted those to draft files while still inserting text. At exact candidate `ComposerInputEvent` is only `DraftChanged`/`Submit`; paste reads only `item.text()`, never enumerates clipboard entries, and `InputBarEvent::PasteFiles` plus its conversion tests are gone. A mixed image+text paste can preserve the text but silently loses the image/file; image-only paste inserts nothing.

### D6 — newly classified in this lane: per-session draft persistence is absent

Oracle refs: `contract/views.ts:18-21`; `stores.ts:18-55`; `DefaultConversationViews.tsx:7-30`; `facade.ts:336-348,721-731`; skeleton test `skeleton.client.spec.tsx:524-535`.  
Candidate refs: `main.rs:4962-4981,10782-10797,1793-1860,18610,18803-18809`; unintegrated conversion artifact `u125a/stores.rs:57-120`.

Oracle drafts are scoped per Session in `dsh.conversation.<sessionId>` and survive session switches/reloads. Candidate creates one native `InputBar` once, reads whatever text is currently in that editor on every render (`main.rs:18610`), hard-codes `draft_rev: 0` (`18808`), never uses the converted conversation store or persistence guard, and performs no draft save/restore in `install_session_runtime` (`1793-1860`). Switching Sessions carries the same text into a different Session instead of restoring each Session's own draft; starting a new session can explicitly clear text belonging to the previous Session (`10790-10796`); reload has no restoration path.

This was not one of fleet45 D1-D3, so it is classified as newly identified here rather than a proven central regression.

## Fleet45 overlap classification

- **Residual:** D1, D2 (ordinary-message aspect), D3.
- **Stale/changed:** the fleet45 command exact-equality-clear mechanism is gone; it is replaced by the broader premature-clear transaction defect D4.
- **Fixed:** none of the three fleet45 defects is fixed.
- **New/changed at exact candidate:** D4 (command transaction regression), D5 (clipboard file/image paste regression).
- **Newly classified in this lane:** D6 (per-Session draft persistence absent).

## Pass/fail matrix

Machine-readable matrix: `analysis-matrix.json`.

| row | status |
| --- | --- |
| in-flight draft immutable/read-only | **fail** |
| in-flight paste refused | **fail** |
| accepted ordinary submission clears committed draft | **fail** |
| accepted command clears only after success | **fail** |
| failed/refused ordinary submission preserves draft | pass-static-narrow |
| failed command preserves draft/claim | **fail** |
| command uses frozen submitting phase | **fail** |
| local echo before Host prompt | pass-static |
| one ordinary in-flight Enter lock | pass-static-narrow |
| successful exact-match clear cuts undo | pass-static-narrow |
| paste inserts over selection and normalizes line endings | pass-static |
| paste is one undo boundary | pass-static |
| mixed image/file+text paste preserves both | **fail** |
| paste strips reference placeholders | **fail** |
| per-session drafts survive switch/reload | **fail** |

## Artifact guide

- `analysis-matrix.json` — machine-readable defect register and pass/fail matrix.
- `static-analysis.json` — exact-candidate hashes, mechanical positive/negative patterns, fleet48 file comparison.
- `fleet45-overlap.json` — fixed/stale/residual/new classification.
- `binary-verification.json`, `build-manifest-copy.json` — exact binary/manifest verification.
- `runtime-results.json`, `runtime-visual-review.json` — runtime probe outcome and manual screenshot interpretation.
- `runtime-blocked.json` — historical initial manifest-absent polling record, explicitly marked superseded by the completed runtime.
- `logs/runtime-lock-owners.jsonl` — observed shared-lock ownership while this lane waited.
- `excerpts/` — numbered exact-candidate and exact-oracle source/test excerpts.
- `logs/commands.log` — reproducible exact commands and runtime probe times.
- `logs/fleet48-to-candidate-lane-files.diffstat`, `logs/composer-view-fleet48-to-candidate.diff`, `logs/inputbar-paste-removal-fleet48-to-candidate.diff.txt`, `logs/command-path-fleet48-to-candidate.diff.txt` — mechanical change evidence.
- `oracle-input-matrix.log`, `oracle-input-bar-paste.log` — focused oracle test output.
- `screenshots/` — runtime screenshots when the serialized probe ran; empty if runtime remained lock-blocked.

Report generated `2026-11-29T09:05:23.729029Z`.
