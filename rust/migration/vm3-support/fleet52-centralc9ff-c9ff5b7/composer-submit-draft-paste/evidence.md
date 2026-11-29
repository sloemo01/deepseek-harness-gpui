# composer-submit-draft-paste validation evidence

Lane: `composer-submit-draft-paste`  
Exact central candidate: `c9ff5b7565c004d124b2c523119c712b01256938` (`gpui-rust-rewrite` snapshot).  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Rust evidence mode: exact `git show c9ff5b7565c004d124b2c523119c712b01256938:<path>` blobs only. No product source edit, branch switch, commit, push, PR, cargo build, dependency install, extra worktree, or broad test suite.

## Verdict

**FAIL — 6 defects.** No fleet45 defect is fixed. D1/D2/D3 are residual; the command-side fleet45 exact-equality mechanism is stale/changed into broader premature-clear defect D4; D5 and D6 remain present/newly classified relative to fleet45.

## Binary freshness, launch, screenshots, and serialized runtime

- Manifest `/Users/devin/dsh-fleet52-runtime/build-manifest.json` candidate: `c9ff5b7565c004d124b2c523119c712b01256938`; built at `2026-11-29T09:59:45.796335+00:00` (`build-manifest-copy.json`).
- Independently verified before launch (`binary-verification.json`): `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, size `59335840`, manifest mtime `2026-11-29T09:59:45.675407+00:00`; `dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, size `58411904`. Both match the manifest.
- Runtime probe started `2026-11-29T10:01:00.994578Z`; it waited for the shared lock without stealing another lane's lock. Lock `/tmp/dsh52-runtime-lock` acquired `2026-11-29T10:03:22.655671Z` by this lane/pid `21003` and released `2026-11-29T10:03:36.449544Z` (`logs/runtime-actions.jsonl`).
- Launched exact binary `/Users/devin/dsh-fleet52-runtime/dsh-gpui` pid `52354` at `2026-11-29T10:03:22.656816Z`; backend ready `2026-11-29T10:03:22.964468Z`; probe finished `2026-11-29T10:03:36.451192Z`. Process tree was killed; `/tmp/dsh52-composer-submit-draft-paste-runtime` was removed before lock release.
- Screenshot times:
- `screenshots/00-boot.png`: 2026-11-29T10:03:24.210930Z, sha256 `6073c2be97f0b6682f2aaac49f7237202090afb49cfcfe2f585c8c6a649bc764`, 1498222 bytes
- `screenshots/01-hero.png`: 2026-11-29T10:03:26.043943Z, sha256 `3265e7e224bbdcb8afc03a718a5feefd9f0054d48009b4f003e3ecd6dd6bb962`, 1498167 bytes
- `screenshots/02-paste-line-endings.png`: 2026-11-29T10:03:27.654153Z, sha256 `967bef1694b628597108d8e9fc49850102d4f69436e4c2148124f8afac0c17e5`, 1501790 bytes
- `screenshots/03-unicode-before-submit.png`: 2026-11-29T10:03:29.506458Z, sha256 `c1704b16ab43a3173eded457214ff954e419217698a61a4850349888681c1c36`, 1501734 bytes
- `screenshots/04-unicode-after-submit.png`: 2026-11-29T10:03:31.165117Z, sha256 `f572c21f0e4b7339eeee38f8dc438a224b65cea349fb8a482cb8e32ecbc726ea`, 1504476 bytes
- `screenshots/05-freeze-180ms.png`: 2026-11-29T10:03:33.854735Z, sha256 `475f11a94af5522142316dcbfe75c7f9bb261840443feabd11dab24cc4136014`, 1589617 bytes
- `screenshots/06-freeze-1580ms.png`: 2026-11-29T10:03:35.416857Z, sha256 `932d6275291a3a58623ca7ec1320037d8c48a40b5ca621e3820816340181ab26`, 1590380 bytes

Runtime caveat: screenshots 05/06 include a native file-picker window (environmental/UI contamination), but it does not obscure the relevant composer/sent row. Screenshots 02/03/04 are empty and therefore inconclusive for paste; the paste defects below rest on exact integrated-source evidence, not those screenshots.

Runtime corroboration for D1/D2 is strong: the freeze burst was logged at `2026-11-29T10:03:33.453783Z`; durable inbox acceptance at `2026-11-29T10:03:33.524Z` contains exactly `FLEET52 freeze probe` (`logs/runtime-session-events.jsonl`), while screenshots 05/06 show the composer containing `FLEET52 freeze probedrift` beside the sent row `FLEET52 freeze probe`.

Visual review:
- `02-paste-line-endings.png`: INCONCLUSIVE runtime paste probe: the composer is visibly empty after the synthetic paste gesture, so this screenshot neither corroborates nor refutes line-ending normalization; exact source evidence is used instead.
- `03-unicode-before-submit.png`: INCONCLUSIVE runtime unicode paste probe: the composer is visibly empty after the synthetic paste gesture, so placeholder survival is not runtime-corroborated in this fleet52 run.
- `04-unicode-after-submit.png`: INCONCLUSIVE runtime unicode submit probe: no unicode submission is visible because the preceding paste did not land in the composer.
- `05-freeze-180ms.png`: Immediately after the Enter+drift burst, the sent user bubble is FLEET52 freeze probe while the composer still contains the original text plus drift.
- `06-freeze-1580ms.png`: After settlement, the durable/sent row remains exactly FLEET52 freeze probe while the composer visibly contains FLEET52 freeze probedrift. This is inconsistent with immutable in-flight content and oracle committed-draft clearing.

## Oracle contract evidence

Focused oracle checks rerun at oracle HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`:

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

`static-analysis.json` records exact source hashes and positive/negative mechanical checks. The lane-critical live files are **byte-identical** to prior central candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`; broader c9ff changes do not intersect these files. This is mechanical revalidation at exact c9ff, not copied fleet45/fleet51 reasoning:

- `rust/apps/dsh-gpui/src/main.rs` `4b545e739bc3cf24a5788c5235c5997c3e61c9a3ad9ed107358d6da71fb35b31`
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs` `2ce0802eca02510f8f71609274d54cfd542adc75b0ef41c02c9435e675aa3dbf`
- `rust/crates/ui-prelude/src/composer_view.rs` `5e7bd06f0dbdf7bd92e4f8ef7baee16205fbce7c22ebd148872567e1b8fb620e`
- `rust/crates/client/ui-core/src/composer/draft_state.rs` `b46362e94710fa0f9f4804ab141dec69ba8ebc868e8ddc34d0e8c198ce13565c`
- `rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs` `b69407dfad1e903447d53be4b8c605a33f01962cb14c6e264f1adfef8a3970a4`
- `rust/crates/client/ui-conversation/src/units/u121b/runtime.rs` `3f3aa38a4a1d52de36e4dab3c92e0a61bb1b0029ad17941ea6f0e33735cb8078`
- `rust/crates/client/ui-conversation/src/units/u125a/stores.rs` `f6cf1f2b538afebad63249443cec5890a1e2e7368304e4312a470f8a86977b71`
- `rust/crates/api/session-controller/src/units/u003/session.rs` `1e0c24f9ddd399d04023ae4d6cbde49c03ad85055f4003005142ebc925ad2fe6`

Negative/positive exact-candidate checks:

- machine-busy-derived: InputBar derives machineBusy/editable from adjudicating/submitting/sending — input_bar.rs:159-166
- composer-input-no-editable: ComposerInput document has no editable/read-only gate — composer_view.rs has no editable/readonly occurrences
- paste-no-machine-gate: paste mutation path lacks machineBusy/locked refusal — composer_view.rs:203-206
- paste-no-placeholder-strip: live paste/Draft.insert does not strip U+FFFC or U+E100..E11D — draft_state.rs:173-178 only normalizes CR/CRLF
- paste-no-file-image-entries: live paste never enumerates ClipboardEntry image/file entries — composer_view.rs:203-206 reads item.text() only
- ordinary-exact-equality-clear: ordinary accepted clear is conditional on exact current draft equality — main.rs:13676
- command-preclear: recognized command path clears before awaiting command outcome — main.rs:12295-12315
- command-okfalse-ignored: execute_command_line only handles Err and ignores Ok(false) — main.rs:12308
- command-attachments-absent: composer command path uses command(), not command_with_attachments() — negative search in main.rs
- no-inputfacade-integration: native shell does not integrate converted InputFacade — negative search in main.rs
- draft-rev-zero: InputBarFacts hard-code draft_rev zero — main.rs:19047
- no-conversation-draft-store: native shell does not use converted per-session draft store — negative search in main.rs; store exists only u125a/stores.rs

## Defects


### composer-submit-draft-paste-D1 — In-flight composer remains mutable; busy state gates only Enter, not editing or paste (high; fleet45: residual)

**Candidate exact-source refs:** `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:152-167`, `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:542-551`, `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:614-621`, `rust/crates/ui-prelude/src/composer_view.rs:21-34`, `rust/crates/ui-prelude/src/composer_view.rs:171-207`, `rust/crates/ui-prelude/src/composer_view.rs:312-333`, `rust/apps/dsh-gpui/src/main.rs:19042-19056`  
**Oracle refs:** `packages/client/ui-conversation/src/client/input/machine.ts:6-9`, `packages/client/ui-conversation/src/client/input/machine.ts:131-153`, `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:162-171`, `packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx:34-42`, `packages/client/ui-conversation/src/client/input/editor/view-binding.ts:165-168`, `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:315-330`

InputBar derives editable=false for Adjudicating/Submitting/Sending and publishes that only as the Enter can_submit gate. ComposerInput itself has no editable/read-only state: backspace/delete, undo/redo, cut, paste, newline insertion, platform text replacement, and IME marking mutate Draft directly. Paste also lacks the oracle machineBusy/locked refusal. Runtime corroboration: after submitting `FLEET52 freeze probe` and posting `drift` behind Enter, screenshots/05-freeze-180ms.png and 06-freeze-1580ms.png show the sent row as exactly `FLEET52 freeze probe` while the composer contains `FLEET52 freeze probedrift`; the durable session log contains only the original sent text.

Reproduction:
1. Submit an ordinary message and keep composer focus.
2. Before Host acceptance/UI settlement, type, paste, delete, cut, undo/redo, or use IME/platform replacement.
3. Oracle: contentEditable=false and paste is refused while machineBusy. Candidate: mutation methods run and republish DraftChanged.
4. For recognized commands there is no busy Submitting phase at all (D4).
### composer-submit-draft-paste-D2 — Accepted ordinary submission still clears only when the mutable current draft exactly equals the original text (high; fleet45: residual for ordinary messages; fleet45 command exact-equality mechanism is stale/changed into D4)

**Candidate exact-source refs:** `rust/apps/dsh-gpui/src/main.rs:13647-13684`  
**Oracle refs:** `packages/client/ui-conversation/src/client/input/machine.ts:205-216`, `packages/client/ui-conversation/src/client/input/facade.ts:801-814`, `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:159-170`

The candidate executes `if admitted && this.composer_draft_text(cx) == draft_text` before clearing. If D1 mutates even one byte while the admission is frozen, acceptance skips the clear and the already-sent text remains in the composer. Oracle acceptance emits commit-draft and clears committed content/history. Runtime final state (`FLEET52 freeze probedrift` left in the composer while `FLEET52 freeze probe` was durable/sent) corroborates the exact-equality failure path.

Reproduction:
1. Submit `hello`.
2. Append ` world` before admission settlement (possible through D1).
3. Observe Host acceptance. Oracle clears committed content; candidate compares current `hello world` with original `hello` and leaves the sent text in the composer.
### composer-submit-draft-paste-D3 — Integrated paste does not strip reference placeholder codepoints (medium; fleet45: residual)

**Candidate exact-source refs:** `rust/crates/ui-prelude/src/composer_view.rs:203-206`, `rust/crates/client/ui-core/src/composer/draft_state.rs:173-178`, `rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:22-25`, `rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:597-615`, `rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs:1159-1172`  
**Oracle refs:** `packages/client/ui-conversation/src/client/input/editor/runtime.ts:41-47`, `packages/client/ui-conversation/src/client/input/editor/runtime.ts:245-267`

Live paste reads only ClipboardItem.text() and calls Draft.insert; Draft.insert normalizes CRLF/CR to LF but does not strip U+FFFC or U+E100..U+E11D. The correct sanitizer exists in the unintegrated u121b rich-document runtime. Even the unintegrated u119b facade paste wrapper normalizes line endings but calls replace_text with unsanitized text. The fleet52 runtime unicode paste probe was inconclusive (screenshots/03 and 04 are empty), so this defect rests on exact integrated-source evidence rather than runtime corroboration.

Reproduction:
1. Paste `A<U+FFFC><U+E100>B` (UTF-8 hex 41 efbfbc ee8480 42).
2. Oracle inserts exactly `AB`; candidate leaves placeholder/private-use codepoints in the draft and submitted text.
### composer-submit-draft-paste-D4 — Claimed-command transaction clears before outcome and loses failure recovery (high; fleet45: stale/changed replacement for the fleet45 command-side exact-equality defect; carried forward unchanged at this candidate)

**Candidate exact-source refs:** `rust/apps/dsh-gpui/src/main.rs:5198-5224`, `rust/apps/dsh-gpui/src/main.rs:12295-12315`, `rust/crates/api/session-controller/src/units/u003/session.rs:652-670`  
**Oracle refs:** `packages/client/ui-conversation/src/client/input/machine.ts:138-145`, `packages/client/ui-conversation/src/client/input/machine.ts:185-203`, `packages/client/ui-conversation/src/client/input/facade.ts:911-950`, `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:332-355`

The composer submit handler canonicalizes a recognized bare/input command and calls execute_command_line(line, true, cx). execute_command_line immediately installs `Draft::new("")` before awaiting `session.command(line)`; its error arm only publishes runtime.error and cannot restore draft or claim. It handles only Err, so Ok(false) is silently treated as success after the draft is gone. It also uses command() rather than command_with_attachments(), so claim-accepted draft attachments are not serialized into commands/execute, and no InputPhase::Submitting transaction exists.

Reproduction:
1. Submit `/goal test` or another recognized input command.
2. The draft disappears before commands/execute settles.
3. Force a transport/handler failure or an unknown-command Ok(false): candidate leaves an empty composer and at most a runtime error; oracle preserves/restores draft+claim for correction and clears only after success.
### composer-submit-draft-paste-D5 — Clipboard image/file payload is silently dropped on paste (high; fleet45: new relative to fleet45 evidence; regression carried forward unchanged from the immediately prior candidate)

**Candidate exact-source refs:** `rust/crates/ui-prelude/src/composer_view.rs:15-19`, `rust/crates/ui-prelude/src/composer_view.rs:203-206`, `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:477-496`  
**Oracle refs:** `packages/client/ui-conversation/src/client/input/editor/keymap.ts:342-358`, `packages/client/ui-conversation/src/client/input/file-intake.ts:21-33`, `packages/client/ui-conversation/tests/input-bar.client.spec.tsx:611-627`

ComposerInputEvent has only DraftChanged/Submit, InputBarEvent has no PasteFiles/PasteImages variant, and paste reads only `item.text()`. It never enumerates clipboard entries for files/images and never routes them to intake. A mixed image+text paste can preserve text but silently loses the image/file; image-only paste inserts nothing. The lane-relevant composer/input files are byte-identical to the prior candidate where this regression was identified.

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
| in-flight draft immutable/read-only | fail | D1 | static exact source + screenshots/05,06 |
| in-flight paste refused | fail | D1 | composer_view.rs paste lacks machineBusy/locked gate |
| accepted ordinary submission clears committed draft | fail | D2 | exact-current-draft equality at main.rs:13676 |
| accepted command clears only after success | fail | D4 | main.rs:12299-12315 clears before await |
| failed/refused ordinary submission preserves draft | pass-static-narrow | - | clear is gated by admitted; does not excuse D1/D2 |
| failed command preserves draft/claim | fail | D4 | draft and claim discarded before settlement |
| command uses frozen submitting phase | fail | D4 | execute_command_line never updates input phase |
| local echo before Host prompt | pass-static | - | begin_text_submission/pending submission path remains present |
| one ordinary in-flight Enter lock | pass-static-narrow | - | composer_submitting/InputPhase::Sending blocks repeated submit, but editing is not locked |
| successful exact-match clear cuts undo | pass-static-narrow | - | set_draft(Draft::new("")) replaces document object/history; contingent on exact equality |
| paste inserts over selection and normalizes line endings | pass-static | - | draft_state.rs:173-178 inserts over selection and normalizes CRLF/CR; fleet52 runtime paste screenshot was empty/inconclusive |
| paste is one undo boundary | pass-static | - | single Draft.insert replacement records one snapshot |
| mixed image/file+text paste preserves both | fail | D5 | only item.text() is consumed; no PasteFiles/PasteImages event |
| paste strips reference placeholders | fail | D3 | static no sanitizer; screenshots/03,04 inconclusive |
| per-session drafts survive switch/reload | fail | D6 | single resident composer, draft_rev 0, no store integration |

## Artifact index

- `result.json`: machine-readable lane result and defect list.
- `analysis-matrix.json`: same matrix plus overlap classification.
- `static-analysis.json`: exact candidate hashes/mechanical checks.
- `fleet45-overlap.json`: fixed/stale/residual/new classification.
- `binary-verification.json`, `build-manifest-copy.json`: freshness proof.
- `runtime-results.json`, `runtime-session-summary.json`, `runtime-visual-review.json`, `logs/runtime-actions.jsonl`, `logs/runtime-session-events.jsonl`: runtime proof.
- `screenshots/*.png`: runtime screenshots; 02/03/04 inconclusive for paste as noted, 05/06 corroborate in-flight mutation.
- `oracle-input-matrix.log`, `oracle-input-bar-paste.log`: oracle test output.
- `excerpts/*.txt`: numbered exact candidate/oracle source excerpts.
- `logs/commands.log`: exact command families and runtime timestamps.
