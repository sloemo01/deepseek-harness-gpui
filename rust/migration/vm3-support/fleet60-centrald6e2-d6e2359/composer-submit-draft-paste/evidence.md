# fleet60 composer-submit-draft-paste validation

- Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- Immediate baseline: fleet58 `725e33f29b3c3e336fa9aade145c7de68d95701b`
- Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Binary built at: `2026-11-29T15:20:18.665153+00:00`; sha256 match: `True`; verified at: `2026-11-29T15:26:23.591333Z`
- Launch time: `None`; screenshot times: `[]`
- Runtime status: `blocked-shared-runtime-lock-active` — Runtime GUI interaction was blocked by the shared /tmp/dsh60-runtime-lock: attempt started 2026-11-29T15:25:30.331006Z and ended as blocked-shared-runtime-lock-active; attempt started 2026-11-29T15:26:58.349722Z and ended as blocked-shared-runtime-lock-active. This lane never acquired, launched, removed, or stole the lock. Static-phase owner evidence: lane=runtime-smoke-version-preview; pid=27539; acquired_at=2026-11-29T15:25:39Z; final owner evidence: lane=bash-jobs-lifecycle-residual fleet60; pid=40497; acquired_at=2026-11-29T15:30:40.814294Z. See runtime-results*.json, logs/runtime-actions*.jsonl, runtime-lock-state-static-phase.json, and runtime-lock-state-final-phase.json. Exact candidate static source evidence remains conclusive for the listed defects.
- Result: **FAIL**, 6 defects. No runtime contradiction is required: exact candidate source mechanically establishes each defect.

## Mechanical freshness / regression check

Between immediate fleet58 central 725e33f29b3c3e336fa9aade145c7de68d95701b and exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200, every lane-relevant implementation file except rust/apps/dsh-gpui/src/main.rs is byte-identical. main.rs changed by 172 insertions and 29 deletions for permission/runtime-context, Browser storage, provider-model, terminal ownership/settings, Account/Appearance, workspace review/preview, and login-shell ordering work, but the mechanical lane-term extraction is empty and exact revalidation relocates the same composer defects at main.rs:5105-5123, 12208-12230, 13586-13597, 1811-1877, 10809-10891, 12016-12038, and 19137. The complete lane-file diff is logs/fleet58-to-candidate-lane-files.diff.txt; lane-term extraction is logs/fleet58-to-candidate-relevant-diff-lines.txt. Post-fleet58 candidate changes do not alter this composer submit/draft/paste implementation surface.


## Pass/fail matrix

| behavior row | status | defect | evidence |
|---|---:|---|---|
| in-flight draft immutable/read-only | fail | D1 | input_bar.rs editable derivation is wired only to can_submit; composer_view.rs mutation methods have no editable gate |
| in-flight paste refused | fail | D1 | composer_view.rs:203-206 paste lacks machineBusy/locked refusal |
| accepted ordinary submission clears committed draft | fail | D2 | exact-current-draft equality at main.rs:13589 |
| accepted command clears only after success | fail | D4 | main.rs:12215 clear precedes main.rs:12221 await |
| failed/refused ordinary submission preserves draft | pass-static-narrow | - | clear is gated by admitted; this narrow row does not excuse D1/D2 |
| failed command preserves draft/claim | fail | D4 | draft and claim discarded before settlement |
| command uses frozen submitting phase | fail | D4 | execute_command_line never updates input phase |
| local echo before Host prompt | pass-static | - | begin_text_submission/session.begin_submission path remains present at main.rs:1684-1742 |
| one ordinary in-flight Enter lock | pass-static-narrow | - | composer_submitting/InputPhase::Sending blocks repeated submit, but editing is not locked |
| successful exact-match clear cuts undo | pass-static-narrow | - | set_draft(Draft::new("")) replaces document object/history; contingent on exact equality |
| paste inserts over selection and normalizes line endings | pass-static | - | draft_state.rs:173-178 inserts over selection and normalizes CRLF/CR |
| paste is one undo boundary | pass-static | - | single Draft.insert replacement records one snapshot at draft_state.rs:267-293 |
| mixed image/file+text paste preserves both | fail | D5 | only item.text() is consumed; no PasteFiles/PasteImages event |
| paste strips reference placeholders | fail | D3 | no integrated sanitizer for U+FFFC/U+E100..U+E11D |
| per-session drafts survive switch/reload | fail | D6 | single resident composer, draft_rev 0, no store integration |

## Defects

### composer-submit-draft-paste-D1: In-flight composer remains mutable; busy state gates only Enter, not editing or paste (high; fleet45 overlap: residual)
InputBar derives editable=false for Adjudicating/Submitting/Sending, but uses that only as the Enter can_submit gate. ComposerInput has no editable/read-only state at all: backspace/delete, undo/redo, cut, paste, newline insertion, platform text replacement, and IME marking mutate Draft directly. Paste has no machineBusy/locked refusal. Exact candidate grep evidence: composer_view.rs contains no editable/readonly/machine_busy/locked occurrence.
Candidate refs: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:152-166`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:542-551`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:614-621`; `rust/crates/ui-prelude/src/composer_view.rs:21-34`; `rust/crates/ui-prelude/src/composer_view.rs:171-205`; `rust/crates/ui-prelude/src/composer_view.rs:312-333`; `rust/apps/dsh-gpui/src/main.rs:19132-19146`
Oracle refs: `packages/client/ui-conversation/src/client/input/machine.ts:131-153`; `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:162-171`; `packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx:34-42`; `packages/client/ui-conversation/src/client/input/editor/view-binding.ts:165-168`; `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:315-330`
Reproduction:
1. Submit an ordinary message and keep composer focus.
2. Before Host acceptance/UI settlement, type, paste, delete, cut, undo/redo, or use IME/platform replacement.
3. Oracle: contentEditable=false and paste is refused while machineBusy. Candidate: mutation methods run and republish DraftChanged.
4. Recognized commands do not even enter a busy Submitting transaction (D4).

### composer-submit-draft-paste-D2: Accepted ordinary submission still clears only when the mutable current draft exactly equals the original text (high; fleet45 overlap: residual for ordinary messages; fleet45 command exact-equality mechanism is stale/changed into D4)
The candidate executes `if admitted && this.composer_draft_text(cx) == draft_text` at main.rs:13589 before clearing. If D1 mutates even one byte while admission is frozen, acceptance skips the clear and already-sent text remains in the composer. Oracle commit-draft removes committed content while retaining only a pure newer suffix and cuts history.
Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13586-13597`
Oracle refs: `packages/client/ui-conversation/src/client/input/machine.ts:205-216`; `packages/client/ui-conversation/src/client/input/facade.ts:801-814`; `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:159-170`
Reproduction:
1. Submit `hello`.
2. Append ` world` before admission settlement (possible through D1).
3. Observe Host acceptance. Oracle clears committed `hello` and retains only the suffix; candidate compares current `hello world` with original `hello` and leaves the sent text in the composer.

### composer-submit-draft-paste-D3: Integrated paste does not strip reference placeholder codepoints (medium; fleet45 overlap: residual)
Live paste reads ClipboardItem.text() and calls Draft.insert; Draft.insert normalizes CRLF/CR to LF but does not strip U+FFFC or U+E100..U+E11D. The live InputBar imports ComposerInput from dsh_ui_prelude at input_bar.rs:12, not u121b. The correct sanitizer exists only in the unintegrated u121b rich-document runtime; the u119b facade paste wrapper also forwards unsanitized text. Exact `git grep sanitize_external_text` finds production uses only inside u121b itself.
Candidate refs: `rust/crates/ui-prelude/src/composer_view.rs:203-206`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:12`; `rust/crates/client/ui-core/src/composer/draft_state.rs:173-178`; `rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:22-25`; `rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:597-604`; `rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs:1159-1172`
Oracle refs: `packages/client/ui-conversation/src/client/input/editor/runtime.ts:41-47`; `packages/client/ui-conversation/src/client/input/editor/runtime.ts:245-267`
Reproduction:
1. Paste `A<U+FFFC><U+E100>B` (UTF-8 hex 41 efbfbc ee8480 42).
2. Oracle inserts exactly `AB`; candidate leaves placeholder/private-use codepoints in the draft and submitted text.

### composer-submit-draft-paste-D4: Claimed-command transaction clears before outcome and loses failure recovery (high; fleet45 overlap: stale/changed replacement for the fleet45 command-side exact-equality defect; residual at exact candidate)
The submit handler canonicalizes a recognized bare/input command and calls execute_command_line(line, true, cx). execute_command_line installs `Draft::new("")` at main.rs:12215 before awaiting `session.command(line)` at main.rs:12221; its error arm only publishes runtime.error and cannot restore draft or claim. It handles only Err, so Ok(false) is silently treated as success after the draft is gone. It uses command() rather than command_with_attachments(), so claim-accepted draft attachments are not serialized, and no InputPhase::Submitting transaction exists.
Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5105-5123`; `rust/apps/dsh-gpui/src/main.rs:12208-12230`; `rust/crates/api/session-controller/src/units/u003/session.rs:652-670`
Oracle refs: `packages/client/ui-conversation/src/client/input/machine.ts:138-145`; `packages/client/ui-conversation/src/client/input/machine.ts:185-203`; `packages/client/ui-conversation/src/client/input/facade.ts:911-950`; `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:332-355`
Reproduction:
1. Submit `/goal test` or another recognized input command.
2. The draft disappears before commands/execute settles.
3. Force a transport/handler failure or an unknown-command Ok(false): candidate leaves an empty composer and at most a runtime error; oracle preserves/restores draft+claim for correction and clears only after success.

### composer-submit-draft-paste-D5: Clipboard image/file payload is silently dropped on paste (high; fleet45 overlap: new relative to fleet45 evidence; residual at exact candidate)
ComposerInputEvent has only DraftChanged/Submit, InputBarEvent has no PasteFiles/PasteImages variant, and paste reads only `item.text()`. It never enumerates clipboard entries for files/images and never routes them to intake. Mixed image+text paste can preserve text but silently loses the binary payload; image-only paste inserts nothing.
Candidate refs: `rust/crates/ui-prelude/src/composer_view.rs:15-19`; `rust/crates/ui-prelude/src/composer_view.rs:203-206`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:477-496`
Oracle refs: `packages/client/ui-conversation/src/client/input/editor/keymap.ts:342-358`; `packages/client/ui-conversation/src/client/input/file-intake.ts:21-33`; `packages/client/ui-conversation/tests/input-bar.client.spec.tsx:611-627`
Reproduction:
1. Copy a mixed image+text payload or an image-only payload.
2. Paste into the composer.
3. Oracle routes files/images to intake and still inserts text; candidate inserts at most text and drops the binary payload without notice.

### composer-submit-draft-paste-D6: Per-session draft persistence/restoration is absent (medium; fleet45 overlap: newly classified after fleet45; residual at exact candidate)
Oracle drafts are semantic per-Session documents persisted under the conversation store and survive session switches/reloads. Candidate installs session runtime without reading/writing any draft store, renders whatever text is in the single resident composer, hard-codes `draft_rev: 0` at main.rs:19137, and never uses the converted u125a store. Starting a new session explicitly clears prior text; switching sessions carries the same text rather than restoring each session draft; reload has no restoration path.
Candidate refs: `rust/apps/dsh-gpui/src/main.rs:1811-1877`; `rust/apps/dsh-gpui/src/main.rs:10809-10891`; `rust/apps/dsh-gpui/src/main.rs:12016-12038`; `rust/apps/dsh-gpui/src/main.rs:19137`; `rust/crates/client/ui-conversation/src/units/u125a/stores.rs:18-120`
Oracle refs: `packages/client/ui-conversation/src/client/contract/views.ts:18-21`; `packages/client/ui-conversation/src/client/stores.ts:18-35`; `packages/client/ui-conversation/src/client/skeleton/DefaultConversationViews.tsx:7-30`; `packages/client/ui-conversation/src/client/input/facade.ts:336-348`; `packages/client/ui-conversation/src/client/input/facade.ts:721-731`
Reproduction:
1. Type different unsent drafts in two Sessions and switch between them, or type a draft and reload the app.
2. Oracle restores the correct per-Session draft; candidate either carries the one resident editor text across Sessions, clears it for a new session, or loses it on reload.

## Runtime evidence

Runtime GUI interaction was blocked by the shared /tmp/dsh60-runtime-lock: attempt started 2026-11-29T15:25:30.331006Z and ended as blocked-shared-runtime-lock-active; attempt started 2026-11-29T15:26:58.349722Z and ended as blocked-shared-runtime-lock-active. This lane never acquired, launched, removed, or stole the lock. Static-phase owner evidence: lane=runtime-smoke-version-preview; pid=27539; acquired_at=2026-11-29T15:25:39Z; final owner evidence: lane=bash-jobs-lifecycle-residual fleet60; pid=40497; acquired_at=2026-11-29T15:30:40.814294Z. See runtime-results*.json, logs/runtime-actions*.jsonl, runtime-lock-state-static-phase.json, and runtime-lock-state-final-phase.json. Exact candidate static source evidence remains conclusive for the listed defects.
No durable runtime user texts were captured.

## Artifact key

- `static-analysis.json`: exact mechanical checks, exact source positions, binary verification, lock state.
- `excerpts/candidate-*.txt` and `excerpts/oracle-*.txt`: small exact line-numbered source evidence.
- `logs/fleet58-to-candidate-lane-files.diff.txt`: complete lane-file diff; `logs/fleet58-to-candidate-relevant-diff-lines.txt`: lane-term diff extraction.
- `pass-fail-matrix.json`, `result.json`, `runtime-input-assessment.json`, `binary-verification.json`, `oracle-candidate-mechanical-comparison.json`.
- `logs/commands-executed.jsonl` and `commands.txt`: exact validation commands.
