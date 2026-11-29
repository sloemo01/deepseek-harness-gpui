# composer-submit-draft-paste validation evidence

Lane: `composer-submit-draft-paste`  
Exact central candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (`gpui-rust-rewrite` snapshot).  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Rust evidence mode: exact `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>` blobs only; no branch switch, worktree, edit, commit, push, PR, cargo build, dependency install, or broad test suite.

## Freshness and serialized runtime

- Manifest `/Users/devin/dsh-fleet51-runtime/build-manifest.json` was present and exact: candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`, built `2026-11-29T09:24:01.185045+00:00` (`build-manifest-copy.json`). No manifest polling was needed.
- Verified `dsh-gpui` before launch at `2026-11-29T09:26:58.996145Z`: sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, exactly matching manifest; size `59335840`; manifest mtime `2026-11-29T09:24:01.073174+00:00` (`binary-verification.json`).
- Shared runtime lock `/tmp/dsh51-runtime-lock` was acquired by this lane at `2026-11-29T09:27:50.093220Z` and released at `2026-11-29T09:28:03.727985Z` (`logs/runtime-actions.jsonl`). Another lane owned it immediately afterward; this lane never stole or removed another owner.
- Launch: `/Users/devin/dsh-fleet51-runtime/dsh-gpui`, pid `82325`, launched `2026-11-29T09:27:50.093439Z`; backend ready `2026-11-29T09:27:50.406250Z`; probe finished `2026-11-29T09:28:03.730282Z`. The app process tree was killed, and `/tmp/dsh51-composer-submit-draft-paste-runtime` was deleted before lock release.
- Screenshots: `00` `09:27:51.777103Z`, `01` `09:27:53.621675Z`, `02` `09:27:55.189123Z`, `03` `09:27:56.964923Z`, `04` `09:27:58.568085Z`, `05` `09:28:01.147596Z`, `06` `09:28:02.687067Z` (`runtime-results.json`).

## Oracle contract evidence

Focused oracle checks were rerun at the oracle HEAD:

```sh
cd /Users/devin/repos/deepseek-harness
pnpm exec vitest run packages/client/ui-conversation/tests/input-matrix.client.spec.tsx --reporter=verbose
pnpm exec vitest run packages/client/ui-conversation/tests/input-bar.client.spec.tsx -t paste --reporter=verbose
```

Results: input matrix **16/16 passed** (`oracle-input-matrix.log`); paste-filtered input-bar run **8 passed, 142 skipped by filter, exit 0** (`oracle-input-bar-paste.log`).

Key oracle facts, with numbered excerpts under `excerpts/`:

- `machine.ts:6-9`: claimed commands and ordinary messages occupy one frozen in-flight slot; the message stays read-only until Host acceptance.
- `machine.ts:138-153`: busy phases reject Enter; claimed commands enter `submitting`, slash adjudication enters `adjudicating`, ordinary messages enter `sending`.
- `machine.ts:185-216`: command success emits commit-draft, command failure returns to claim/editing; ordinary acceptance emits commit-draft, refusal/failure does not.
- `facade.ts:801-814`: commit-draft clears committed content and cuts undo history.
- `facade.ts:911-950`: command submission serializes accepted attachments, executes the claim, and preserves draft/attachments on serialization, transport, or handler failure.
- `InputBar.tsx:162-171` plus `ComposerContentEditable.tsx:34-42`: machine-busy means `editable=false`/`contentEditable=false`.
- `view-binding.ts:165-168`: paste is refused while machine-busy or locked.
- `runtime.ts:41-47,245-267`: pasted/external text strips U+FFFC and U+E100..U+E11D, inserts over the selection, and forms an independent undo boundary.
- `keymap.ts:342-358` and `input-bar.client.spec.tsx:611-627`: mixed file/image+text paste routes files to intake and still inserts text.
- `contract/views.ts:18-21`, `stores.ts:18-35`, `DefaultConversationViews.tsx:7-30`, `facade.ts:336-348,721-731`: drafts are per-Session semantic documents persisted through the conversation store and survive switches/reloads.

## Exact-candidate mechanical comparison

`static-analysis.json` records exact source hashes, positive/negative mechanical checks, and the diff relationship to prior central candidate `2af33fae601a4cfcadca2582fa313f4737286564`:

- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs` and `rust/crates/ui-prelude/src/composer_view.rs` are byte-identical to the prior candidate.
- `rust/apps/dsh-gpui/src/main.rs` changed elsewhere, but no diff hunk intersects the lane-relevant submit-routing (`5160-5225`), command execution (`12295-12316`), ordinary admission (`13530-13688`), session install (`1872-1925`), new-session draft (`10961-11067`), or input facts (`19042-19056`) regions. Thus fleet50 lane conclusions were revalidated mechanically rather than copied.
- `rust/crates/api/session-controller/src/units/u003/session.rs` changed only in test scaffolding for an unrelated model-catalog trait extension; `command()`/`command_with_attachments()` lines used here are unchanged in behavior.
- Negative exact-candidate checks: no `editable` or read-only document gate in `composer_view.rs`; no `ClipboardEntry`/`.entries()` in live paste; no `PasteFiles`/`PasteImages` event; no `InputFacade` integration in `main.rs`; no `command_with_attachments` use in `main.rs`; no conversation draft store use in `main.rs`.

## Runtime observations

Runtime is corroboration, not a substitute for the exact-source defects:

- `screenshots/02-paste-line-endings.png`: pasted mixed CRLF/CR text visibly became three lines (`paste_alpha`, `paste_beta`, `paste_gamma`), corroborating the line-ending normalization pass.
- `screenshots/03-unicode-before-submit.png`: after pasting hex `41 efbfbc ee8480 42`, the composer visibly shows `A` + placeholder/missing glyph + `B`. `screenshots/04-unicode-after-submit.png` shows the submitted bubble/title retaining that glyph. The exact codepoint cannot be distinguished visually, but at least one oracle-forbidden placeholder survived.
- Freeze probe action was logged at `2026-11-29T09:28:00.806232Z`; the durable inbox acceptance event is timestamped `2026-11-29T09:28:00.849Z` (`logs/runtime-session-events.jsonl`). The durable user text is exactly `FLEET51 freeze probe` (hex `464c454554353120667265657a652070726f6265`).
- `screenshots/05-freeze-180ms.png` and especially `screenshots/06-freeze-1580ms.png` show the sent bubble exactly `FLEET51 freeze probe` while the composer visibly contains `FLEET51 freeze probedrift`. Even accounting for the narrow synthetic-key delivery window, this final state is inconsistent with the oracle's atomic read-only-in-flight/commit-draft behavior and directly matches the candidate's exact-equality clear defect.
- The isolated profile intentionally lacked a model credential; downstream turn failure is not itself treated as a defect. Session raw events are copied in `logs/runtime-session-events.jsonl`.

## Defects at exact candidate

### D1 — residual: in-flight composer remains mutable; busy state gates only Enter, not editing/paste

Oracle refs: `machine.ts:6-9,131-153`; `InputBar.tsx:162-171`; `ComposerContentEditable.tsx:34-42`; `view-binding.ts:165-168`; `input-matrix.client.spec.tsx:315-330`.  
Candidate refs: `input_bar.rs:152-167,542-551,614-621`; `composer_view.rs:21-34,171-207,312-333`; `main.rs:19042-19056`.

`InputBar` computes `editable=false` for busy phases, but the actual `ComposerInput` document type has no editable/read-only state. Delete/backspace (`composer_view.rs:171-173`), undo/redo (`179-189`), cut (`191-199`), paste (`203-206`), newline insertion (`108-110`), platform text replacement (`312-320`), and IME marking (`323-333`) mutate `Draft` directly. `can_submit` is only consulted in Enter resolution. Paste lacks the oracle's machineBusy/locked refusal. Runtime freeze screenshots corroborate the violation.

Reproduction: submit an ordinary message, keep focus in the composer, then type/paste/delete/cut/undo/use IME before Host acceptance/UI settlement. Oracle contenteditable is false and paste is refused; candidate mutates the draft.

### D2 — residual for ordinary messages: accepted clear still depends on exact current-draft equality

Oracle refs: `machine.ts:205-216`; `facade.ts:801-814`; `input-matrix.client.spec.tsx:159-170`.  
Candidate ref: `main.rs:13647-13684`.

The candidate clears only under `if admitted && this.composer_draft_text(cx) == draft_text`. If D1 changes even one byte, acceptance skips the clear and the already-sent text remains in the composer. Oracle acceptance emits commit-draft and clears committed content/history. Runtime final state (`FLEET51 freeze probedrift` left in composer while `FLEET51 freeze probe` was sent) corroborates this path.

### D3 — residual: paste does not strip reference placeholder codepoints

Oracle refs: `runtime.ts:41-47,245-267`.  
Candidate refs: `composer_view.rs:203-206`; `draft_state.rs:173-178`; contrast `u121b/runtime.rs:22-25,597-615`; auxiliary unintegrated `u119b/input_facade.rs:1159-1172`.

Live paste reads `item.text()` and calls `Draft.insert`; `Draft.insert` only normalizes CRLF/CR to LF. It does not strip U+FFFC or U+E100..U+E11D. The correct sanitizer exists in the unintegrated u121b rich-document runtime. Runtime paste `A<U+FFFC><U+E100>B` visibly retained a placeholder/missing glyph in composer and submitted text.

### D4 — changed regression carried forward: claimed-command transaction clears before outcome and loses failure recovery

Oracle refs: `machine.ts:138-145,185-203`; `facade.ts:911-950`; `input-matrix.client.spec.tsx:332-355`.  
Candidate refs: `main.rs:5198-5224,12295-12315`; `session.rs:652-670`.

The composer submit handler canonicalizes a recognized bare/input command and calls `execute_command_line(line, true, cx)`. That function immediately replaces the editor with `Draft::new("")` at `main.rs:12299-12304`, then awaits `session.command(line)`. The error arm only publishes `runtime.error`; it cannot restore draft or claim because both were already discarded. `session.command()` returns `RemoteResult<bool>`, but only `Err` is handled; `Ok(false)` is silently treated as success. The path uses `command()` rather than `command_with_attachments()`, so claim-accepted draft attachments are never serialized into `commands/execute`. No `InputPhase::Submitting` transaction exists.

Reproduction: submit `/goal test`. The draft disappears before the Host command settles. Force a transport/handler failure or unknown-command `Ok(false)`: candidate leaves an empty composer, whereas oracle preserves/restores the draft and claim for correction and clears only after success.

### D5 — newer regression carried forward: clipboard image/file payload is dropped on paste

Oracle refs: `keymap.ts:342-358`; `file-intake.ts:21-33`; `input-bar.client.spec.tsx:611-627`.  
Candidate refs: `composer_view.rs:15-19,203-206`; `input_bar.rs:477-496`.

`ComposerInputEvent` is only `DraftChanged`/`Submit`; `InputBarEvent` has no paste-file/image variant. Paste reads only `item.text()`, never enumerates clipboard entries, and never routes binary payloads to intake. A mixed image+text paste can preserve the text but silently loses the image/file; image-only paste inserts nothing.

### D6 — newly classified after fleet45, still residual: per-session draft persistence is absent

Oracle refs: `contract/views.ts:18-21`; `stores.ts:18-35`; `DefaultConversationViews.tsx:7-30`; `facade.ts:336-348,721-731`.  
Candidate refs: `main.rs:1872-1925,10919-11067,18849-18850,19042-19056`; unintegrated conversion artifact `u125a/stores.rs:18-120`.

Oracle drafts are scoped per Session in the conversation store and survive session switches/reloads. Candidate creates/uses one resident native composer, reads whatever text is currently in that editor, hard-codes `draft_rev: 0`, never uses the converted conversation store, and performs no draft save/restore in `install_session_runtime`. Switching Sessions carries the same text instead of restoring each Session's draft; starting a new session can clear text belonging to the previous Session; reload has no restoration path.

## Fleet45 overlap classification

- **Residual:** D1, D2 ordinary-message aspect, D3.
- **Stale/changed:** fleet45's command exact-equality-clear mechanism is gone; it is replaced by the broader premature-clear transaction defect D4, still present here.
- **Fixed:** none of the three fleet45 defects is fixed.
- **New/changed since fleet45:** D4 command transaction regression, D5 clipboard file/image paste regression.
- **Newly classified after fleet45:** D6 per-Session draft persistence absence.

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
| paste inserts over selection and normalizes line endings | pass-runtime |
| paste is one undo boundary | pass-static |
| mixed image/file+text paste preserves both | **fail** |
| paste strips reference placeholders | **fail** |
| per-session drafts survive switch/reload | **fail** |

## Artifact guide

- `result.json` — lane-level structured result and defect register.
- `analysis-matrix.json` — machine-readable defects and pass/fail matrix.
- `static-analysis.json` — exact-candidate hashes, positive/negative patterns, previous-candidate comparison.
- `fleet45-overlap.json` — fixed/stale/residual/new classification.
- `binary-verification.json`, `build-manifest-copy.json` — binary freshness and hash evidence.
- `runtime-results.json`, `runtime-session-summary.json`, `runtime-visual-review.json` — runtime outcome and screenshot interpretation.
- `logs/runtime-actions.jsonl`, `logs/runtime-session-events.jsonl`, `logs/dsh-gpui.stdout.log`, `logs/dsh-gpui.stderr.log`, `logs/commands.log` — runtime/action/command evidence.
- `logs/fleet50-to-candidate-lane-files.diffstat`, `logs/main-fleet50-to-candidate.diff.txt` — mechanical change evidence.
- `excerpts/` — numbered exact-candidate and exact-oracle source excerpts.
- `oracle-input-matrix.log`, `oracle-input-bar-paste.log` — focused oracle test output.
- `screenshots/` — runtime screenshots. No binaries, node_modules, target dirs, payload caches, or large runtime state were copied.

Report generated `2026-11-29T09:31:27Z`.
