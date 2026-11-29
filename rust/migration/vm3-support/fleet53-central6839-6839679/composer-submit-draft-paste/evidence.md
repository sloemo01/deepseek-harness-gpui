# fleet53 composer-submit-draft-paste evidence

- Lane: `composer-submit-draft-paste`
- Exact candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`
- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Verdict: **fail**, 6 defects
- Generated: `2026-11-29T11:19:00.931936Z`
- Runtime status: `completed`
- Binary built at: `2026-11-29T10:56:56.692688+00:00`
- Binary sha256: `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`
- Launch UTC: `2026-11-29T11:16:55.926849Z`
- Screenshot times: `{"screenshots/00-boot.png": "2026-11-29T11:16:57.468242Z", "screenshots/01-hero.png": "2026-11-29T11:16:58.014852Z", "screenshots/02-paste-line-endings.png": "2026-11-29T11:16:59.630442Z", "screenshots/03-unicode-before-submit.png": "2026-11-29T11:17:01.449175Z", "screenshots/04-typed-before-submit.png": "2026-11-29T11:17:02.031405Z", "screenshots/04a-submit-180ms.png": "2026-11-29T11:17:02.393911Z", "screenshots/05-freeze-980ms.png": "2026-11-29T11:17:03.356186Z", "screenshots/06-freeze-2380ms.png": "2026-11-29T11:17:04.900444Z"}`

## Freshness and serialization

`/Users/devin/dsh-fleet53-runtime/build-manifest.json` names candidate `6839679c8d6163bd9a392e397c242a1b385b661f` and was copied to `build-manifest-copy.json`.
Binary precheck completed at `2026-11-29T11:00:04.100277Z`; immediate prelaunch verification completed at `2026-11-29T11:16:55.925286Z`. Runtime lock acquisition/release: `2026-11-29T11:16:55.926676Z` / `2026-11-29T11:17:05.957963Z`; isolated GUI pid `88526` was terminated before release, `/tmp/dsh53-composer-submit-draft-paste-runtime` is absent after cleanup, and the lock path was free after the probe.
`binary-verification.json` records sha256, size, mtime, and verification time for both `dsh` and `dsh-gpui`; the launched GUI binary is the manifest-described `/Users/devin/dsh-fleet53-runtime/dsh-gpui`. The runtime probe serializes all app launch/GUI interaction through `/tmp/dsh53-runtime-lock`, writes owner/pid inside that directory, kills only its isolated process tree, deletes `/tmp/dsh53-composer-submit-draft-paste-runtime`, and then removes the lock.

## Mechanical candidate-delta review

The exact lane-critical files are byte-identical between `c9ff5b7565c004d124b2c523119c712b01256938` and `6839679c8d6163bd9a392e397c242a1b385b661f`:

- `rust/apps/dsh-gpui/src/main.rs` `4b545e739bc3cf24a5788c5235c5997c3e61c9a3ad9ed107358d6da71fb35b31`
- `rust/crates/api/session-controller/src/units/u003/session.rs` `1e0c24f9ddd399d04023ae4d6cbde49c03ad85055f4003005142ebc925ad2fe6`
- `rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs` `b69407dfad1e903447d53be4b8c605a33f01962cb14c6e264f1adfef8a3970a4`
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs` `2ce0802eca02510f8f71609274d54cfd542adc75b0ef41c02c9435e675aa3dbf`
- `rust/crates/client/ui-conversation/src/units/u121b/runtime.rs` `3f3aa38a4a1d52de36e4dab3c92e0a61bb1b0029ad17941ea6f0e33735cb8078`
- `rust/crates/client/ui-conversation/src/units/u125a/stores.rs` `f6cf1f2b538afebad63249443cec5890a1e2e7368304e4312a470f8a86977b71`
- `rust/crates/client/ui-core/src/composer/draft_state.rs` `b46362e94710fa0f9f4804ab141dec69ba8ebc868e8ddc34d0e8c198ce13565c`
- `rust/crates/ui-prelude/src/composer_view.rs` `5e7bd06f0dbdf7bd92e4f8ef7baee16205fbce7c22ebd148872567e1b8fb620e`

`git diff --name-only c9ff5b7565c004d124b2c523119c712b01256938 6839679c8d6163bd9a392e397c242a1b385b661f` reports 31 changed files. The only composer/input-like names are backend `session-controller/u002` composition files. `rust/apps/dsh-gpui/src/main.rs`, `ui-conversation`, `ui-prelude`, `ui-core` composer/draft files, and `session-controller/u003/session.rs` are unchanged. The u002 delta concerns JS pre-step/tool mirroring and prompt/session composition; it does not intersect the input machine, paste sanitizer, command pre-clearing in `main.rs`, or draft-store integration. See `logs/c9ff-to-6839679-all.diffstat`, `logs/c9ff-to-6839679-session-u002.diff.txt`, and `static-analysis.json`.

## Oracle evidence

Focused oracle tests were rerun at oracle HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`:

- `pnpm exec vitest run packages/client/ui-conversation/tests/input-matrix.client.spec.tsx --reporter=verbose` — exit 0, 16/16 passed (`oracle-input-matrix.log`).
- `pnpm exec vitest run packages/client/ui-conversation/tests/input-bar.client.spec.tsx -t paste --reporter=verbose` — exit 0, 8 passed / 142 skipped by the paste filter (`oracle-input-bar-paste.log`).

Numbered exact candidate and oracle source excerpts are under `excerpts/`.

## Runtime evidence

Runtime probe output is in `runtime-results.json`, `runtime-session-summary.json`, `runtime-visual-review.json`, `logs/runtime-actions.jsonl`, `logs/runtime-session-events.jsonl`, and `screenshots/`. Runtime binary matched the fleet53 manifest and launched at 2026-11-29T11:16:55.926849Z; GUI keyboard/paste delivery was inconclusive (no session user text), so runtime screenshots are not product-behavior proof.

## Defects

### composer-submit-draft-paste-D1 — In-flight composer remains mutable; busy state gates only Enter, not editing or paste (high; fleet45: residual)

**Candidate exact-source refs:** `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:152-167`, `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:542-551`, `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:614-621`, `rust/crates/ui-prelude/src/composer_view.rs:21-34`, `rust/crates/ui-prelude/src/composer_view.rs:171-207`, `rust/crates/ui-prelude/src/composer_view.rs:312-333`, `rust/apps/dsh-gpui/src/main.rs:19042-19056`  
**Oracle refs:** `packages/client/ui-conversation/src/client/input/machine.ts:6-9`, `packages/client/ui-conversation/src/client/input/machine.ts:131-153`, `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:162-171`, `packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx:34-42`, `packages/client/ui-conversation/src/client/input/editor/view-binding.ts:165-168`, `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:315-330`

InputBar derives editable=false for Adjudicating/Submitting/Sending, but publishes that only as the Enter can_submit gate. ComposerInput has no editable/read-only state: backspace/delete, undo/redo, cut, paste, newline insertion, platform text replacement, and IME marking mutate Draft directly. Paste has no machineBusy/locked refusal. Runtime launch completed under the lock, but synthetic keyboard delivery was inconclusive: screenshots show no pasted/typed text and the session log has no user message, so the exact integrated-source proof is authoritative.

Reproduction:
1. Submit an ordinary message and keep composer focus.
2. Before Host acceptance/UI settlement, type, paste, delete, cut, undo/redo, or use IME/platform replacement.
3. Oracle: contentEditable=false and paste is refused while machineBusy. Candidate: mutation methods run and republish DraftChanged.
4. For recognized commands there is no busy Submitting phase at all (D4).
### composer-submit-draft-paste-D2 — Accepted ordinary submission still clears only when the mutable current draft exactly equals the original text (high; fleet45: residual for ordinary messages; fleet45 command exact-equality mechanism is stale/changed into D4)

**Candidate exact-source refs:** `rust/apps/dsh-gpui/src/main.rs:13647-13684`  
**Oracle refs:** `packages/client/ui-conversation/src/client/input/machine.ts:205-216`, `packages/client/ui-conversation/src/client/input/facade.ts:801-814`, `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:159-170`

The candidate executes `if admitted && this.composer_draft_text(cx) == draft_text` before clearing. If D1 mutates even one byte while the admission is frozen, acceptance skips the clear and already-sent text remains in the composer. Oracle acceptance emits commit-draft and clears committed content/history.

Reproduction:
1. Submit `hello`.
2. Append ` world` before admission settlement (possible through D1).
3. Observe Host acceptance. Oracle clears committed content; candidate compares current `hello world` with original `hello` and leaves the sent text in the composer.
### composer-submit-draft-paste-D3 — Integrated paste does not strip reference placeholder codepoints (medium; fleet45: residual)

**Candidate exact-source refs:** `rust/crates/ui-prelude/src/composer_view.rs:203-206`, `rust/crates/client/ui-core/src/composer/draft_state.rs:173-178`, `rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:22-25`, `rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:597-615`, `rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs:1159-1172`  
**Oracle refs:** `packages/client/ui-conversation/src/client/input/editor/runtime.ts:41-47`, `packages/client/ui-conversation/src/client/input/editor/runtime.ts:245-267`

Live paste reads only ClipboardItem.text() and calls Draft.insert; Draft.insert normalizes CRLF/CR to LF but does not strip U+FFFC or U+E100..U+E11D. The correct sanitizer exists only in the unintegrated u121b rich-document runtime; the unintegrated u119b facade paste wrapper also passes unsanitized text to replace_text.

Reproduction:
1. Paste `A<U+FFFC><U+E100>B` (UTF-8 hex 41 efbfbc ee8480 42).
2. Oracle inserts exactly `AB`; candidate leaves placeholder/private-use codepoints in the draft and submitted text.
### composer-submit-draft-paste-D4 — Claimed-command transaction clears before outcome and loses failure recovery (high; fleet45: stale/changed replacement for the fleet45 command-side exact-equality defect; residual at exact candidate)

**Candidate exact-source refs:** `rust/apps/dsh-gpui/src/main.rs:5198-5224`, `rust/apps/dsh-gpui/src/main.rs:12295-12315`, `rust/crates/api/session-controller/src/units/u003/session.rs:652-670`  
**Oracle refs:** `packages/client/ui-conversation/src/client/input/machine.ts:138-145`, `packages/client/ui-conversation/src/client/input/machine.ts:185-203`, `packages/client/ui-conversation/src/client/input/facade.ts:911-950`, `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:332-355`

The composer submit handler canonicalizes a recognized bare/input command and calls execute_command_line(line, true, cx). execute_command_line installs `Draft::new("")` before awaiting `session.command(line)`; its error arm only publishes runtime.error and cannot restore draft or claim. It handles only Err, so Ok(false) is silently treated as success after the draft is gone. It uses command() rather than command_with_attachments(), so claim-accepted draft attachments are not serialized into commands/execute, and no InputPhase::Submitting transaction exists.

Reproduction:
1. Submit `/goal test` or another recognized input command.
2. The draft disappears before commands/execute settles.
3. Force a transport/handler failure or an unknown-command Ok(false): candidate leaves an empty composer and at most a runtime error; oracle preserves/restores draft+claim for correction and clears only after success.
### composer-submit-draft-paste-D5 — Clipboard image/file payload is silently dropped on paste (high; fleet45: new relative to fleet45 evidence; residual at exact candidate)

**Candidate exact-source refs:** `rust/crates/ui-prelude/src/composer_view.rs:15-19`, `rust/crates/ui-prelude/src/composer_view.rs:203-206`, `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:477-496`  
**Oracle refs:** `packages/client/ui-conversation/src/client/input/editor/keymap.ts:342-358`, `packages/client/ui-conversation/src/client/input/file-intake.ts:21-33`, `packages/client/ui-conversation/tests/input-bar.client.spec.tsx:611-627`

ComposerInputEvent has only DraftChanged/Submit, InputBarEvent has no PasteFiles/PasteImages variant, and paste reads only `item.text()`. It never enumerates clipboard entries for files/images and never routes them to intake. Mixed image+text paste can preserve text but silently loses the binary payload; image-only paste inserts nothing.

Reproduction:
1. Copy a mixed image+text payload or an image-only payload.
2. Paste into the composer.
3. Oracle routes files/images to intake and still inserts text; candidate inserts at most text and drops the binary payload without notice.
### composer-submit-draft-paste-D6 — Per-session draft persistence/restoration is absent (medium; fleet45: newly classified after fleet45; residual at exact candidate)

**Candidate exact-source refs:** `rust/apps/dsh-gpui/src/main.rs:1872-1925`, `rust/apps/dsh-gpui/src/main.rs:10919-11067`, `rust/apps/dsh-gpui/src/main.rs:18849-18850`, `rust/apps/dsh-gpui/src/main.rs:19042-19056`, `rust/crates/client/ui-conversation/src/units/u125a/stores.rs:18-120`  
**Oracle refs:** `packages/client/ui-conversation/src/client/contract/views.ts:18-21`, `packages/client/ui-conversation/src/client/stores.ts:18-35`, `packages/client/ui-conversation/src/client/skeleton/DefaultConversationViews.tsx:7-30`, `packages/client/ui-conversation/src/client/input/facade.ts:336-348`, `packages/client/ui-conversation/src/client/input/facade.ts:721-731`

Oracle drafts are semantic per-Session documents persisted under the conversation store and survive session switches/reloads. Candidate installs session runtime without reading/writing any draft store, renders whatever text is in the single resident composer, hard-codes `draft_rev: 0`, and never uses the converted u125a store. Starting a new session can explicitly clear prior text; switching sessions carries the same text rather than restoring each session draft; reload has no restoration path.

Reproduction:
1. Type different unsent drafts in two Sessions and switch between them, or type a draft and reload the app.
2. Oracle restores the correct per-Session draft; candidate either carries the one resident editor text across Sessions, clears it for a new session, or loses it on reload.

## Pass/fail matrix

| behavior row | status | defect | evidence |
|---|---:|---|---|
| in-flight draft immutable/read-only | fail | D1 | input_bar.rs editable derivation is wired only to can_submit; composer_view.rs mutation methods have no editable gate |
| in-flight paste refused | fail | D1 | composer_view.rs:203-206 paste lacks machineBusy/locked refusal |
| accepted ordinary submission clears committed draft | fail | D2 | exact-current-draft equality at main.rs:13676 |
| accepted command clears only after success | fail | D4 | main.rs:12299-12315 clears before await |
| failed/refused ordinary submission preserves draft | pass-static-narrow | - | clear is gated by admitted; does not excuse D1/D2 |
| failed command preserves draft/claim | fail | D4 | draft and claim discarded before settlement |
| command uses frozen submitting phase | fail | D4 | execute_command_line never updates input phase |
| local echo before Host prompt | pass-static | - | begin_text_submission/pending submission path remains present |
| one ordinary in-flight Enter lock | pass-static-narrow | - | composer_submitting/InputPhase::Sending blocks repeated submit, but editing is not locked |
| successful exact-match clear cuts undo | pass-static-narrow | - | set_draft(Draft::new("")) replaces document object/history; contingent on exact equality |
| paste inserts over selection and normalizes line endings | pass-static | - | draft_state.rs:173-178 inserts over selection and normalizes CRLF/CR |
| paste is one undo boundary | pass-static | - | single Draft.insert replacement records one snapshot |
| mixed image/file+text paste preserves both | fail | D5 | only item.text() is consumed; no PasteFiles/PasteImages event |
| paste strips reference placeholders | fail | D3 | no integrated sanitizer for U+FFFC/U+E100..U+E11D |
| per-session drafts survive switch/reload | fail | D6 | single resident composer, draft_rev 0, no store integration |

## Artifact index

- `result.json`: machine-readable lane result and defect list.
- `analysis-matrix.json`: matrix plus overlap classification and session-log facts.
- `static-analysis.json`: exact candidate hashes, mechanical checks, oracle HEAD, central-delta assessment.
- `fleet45-overlap.json`: fixed/stale/residual/new classification.
- `binary-verification.json`, `build-manifest-copy.json`: freshness proof.
- `runtime-results.json`, `runtime-session-summary.json`, `runtime-visual-review.json`, `logs/runtime-actions.jsonl`, `logs/runtime-session-events.jsonl`: runtime proof when completed.
- `screenshots/*.png`: runtime screenshots.
- `oracle-input-matrix.log`, `oracle-input-bar-paste.log`: focused oracle test output.
- `excerpts/*.txt`: numbered exact candidate/oracle source excerpts.
- `logs/commands.log`: exact command families and runtime timestamps.
