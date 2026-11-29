# fleet55 composer-submit-draft-paste evidence

Status: **fail** — 6 defects remain residual at exact central commit `973e20525b92dc7cd03d9f693c4dac30531dc9eb`.

## Method and freshness

- Candidate source was read only with `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:<path>`; the mutable parent checkout was not used as evidence.
- TypeScript oracle checkout HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Static generation UTC: `2026-11-29T12:17:29.669347Z`; result assembly UTC: `2026-11-29T12:21:11.420941Z`.
- Manifest binary commit: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`; SHA256 match: `True`; manifest build time: `2026-11-29T12:16:25.255056+00:00`; verification time: `2026-11-29T12:17:29.668787Z`.
- Runtime status: `blocked-shared-runtime-lock-active`. Runtime was not launched because /tmp/dsh55-runtime-lock was already present when checked (initial owner lane bash-jobs-lifecycle-residual pid 40072 acquired at 2026-11-29T12:17:04Z; the lock was later owned by active lane prompt-error-cancel-surface pid 42632). This lane never acquired, removed, or stole the shared lock and did not launch any dsh/dsh-gpui process (runtime-lock-blocker.json). Exact candidate static source evidence is authoritative.
- Runtime lock: the probe uses `/tmp/dsh55-runtime-lock` and never steals an existing lock. No product source was edited, committed, pushed, or built.

## Mechanical delta from fleet54 immediate baseline

Between fleet54 central 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057 and exact candidate 973e20525b92dc7cd03d9f693c4dac30531dc9eb, 34 files changed. Every lane file except rust/apps/dsh-gpui/src/main.rs is byte-identical. The main.rs diff contains no added or removed composer submit, ordinary admission, command execution, paste, draft-store, InputPhase, editable-gate, or draft_rev line; the composer-adjacent delta is user-question rendering ahead of the composer plus an AnyElement conversion. The post-fleet54 permission/browser/model/question changes are outside this lane or do not alter the cited composer mechanism.

Lane-file byte comparison is in `static-analysis.json`; exact source excerpts are in `excerpts/`; oracle excerpts are paired there with the same behavioral rows.

## Defects

### composer-submit-draft-paste-D1 — In-flight composer remains mutable; busy state gates only Enter, not editing or paste (high; residual)

InputBar derives editable=false for Adjudicating/Submitting/Sending, but publishes that only as the Enter can_submit gate. ComposerInput has no editable/read-only state: backspace/delete, undo/redo, cut, paste, newline insertion, platform text replacement, and IME marking mutate Draft directly. Paste has no machineBusy/locked refusal. Runtime was not launched because /tmp/dsh55-runtime-lock was already present when checked (initial owner lane bash-jobs-lifecycle-residual pid 40072 acquired at 2026-11-29T12:17:04Z; the lock was later owned by active lane prompt-error-cancel-surface pid 42632). This lane never acquired, removed, or stole the shared lock and did not launch any dsh/dsh-gpui process (runtime-lock-blocker.json). Exact candidate static source evidence is authoritative.

Reproduction: Submit an ordinary message and keep composer focus.; Before Host acceptance/UI settlement, type, paste, delete, cut, undo/redo, or use IME/platform replacement.; Oracle: contentEditable=false and paste is refused while machineBusy. Candidate: mutation methods run and republish DraftChanged.; For recognized commands there is no busy Submitting phase at all (D4).

### composer-submit-draft-paste-D2 — Accepted ordinary submission still clears only when the mutable current draft exactly equals the original text (high; residual for ordinary messages; fleet45 command exact-equality mechanism is stale/changed into D4)

The candidate executes `if admitted && this.composer_draft_text(cx) == draft_text` at main.rs:13510 before clearing. If D1 mutates even one byte while the admission is frozen, acceptance skips the clear and already-sent text remains in the composer. Oracle acceptance emits commit-draft and clears committed content/history.

Reproduction: Submit `hello`.; Append ` world` before admission settlement (possible through D1).; Observe Host acceptance. Oracle clears committed content; candidate compares current `hello world` with original `hello` and leaves the sent text in the composer.

### composer-submit-draft-paste-D3 — Integrated paste does not strip reference placeholder codepoints (medium; residual)

Live paste reads only ClipboardItem.text() and calls Draft.insert; Draft.insert normalizes CRLF/CR to LF but does not strip U+FFFC or U+E100..U+E11D. The correct sanitizer exists only in the unintegrated u121b rich-document runtime; the unintegrated u119b facade paste wrapper also passes unsanitized text to replace_text. Exact `git grep sanitize_external_text` finds no production caller outside u121b itself.

Reproduction: Paste `A<U+FFFC><U+E100>B` (UTF-8 hex 41 efbfbc ee8480 42).; Oracle inserts exactly `AB`; candidate leaves placeholder/private-use codepoints in the draft and submitted text.

### composer-submit-draft-paste-D4 — Claimed-command transaction clears before outcome and loses failure recovery (high; stale/changed replacement for the fleet45 command-side exact-equality defect; residual at exact candidate)

The composer submit handler canonicalizes a recognized bare/input command and calls execute_command_line(line, true, cx). execute_command_line installs `Draft::new("")` at main.rs:12136 before awaiting `session.command(line)` at main.rs:12142; its error arm only publishes runtime.error and cannot restore draft or claim. It handles only Err, so Ok(false) is silently treated as success after the draft is gone. It uses command() rather than command_with_attachments(), so claim-accepted draft attachments are not serialized into commands/execute, and no InputPhase::Submitting transaction exists.

Reproduction: Submit `/goal test` or another recognized input command.; The draft disappears before commands/execute settles.; Force a transport/handler failure or an unknown-command Ok(false): candidate leaves an empty composer and at most a runtime error; oracle preserves/restores draft+claim for correction and clears only after success.

### composer-submit-draft-paste-D5 — Clipboard image/file payload is silently dropped on paste (high; new relative to fleet45 evidence; residual at exact candidate)

ComposerInputEvent has only DraftChanged/Submit, InputBarEvent has no PasteFiles/PasteImages variant, and paste reads only `item.text()`. It never enumerates clipboard entries for files/images and never routes them to intake. Mixed image+text paste can preserve text but silently loses the binary payload; image-only paste inserts nothing.

Reproduction: Copy a mixed image+text payload or an image-only payload.; Paste into the composer.; Oracle routes files/images to intake and still inserts text; candidate inserts at most text and drops the binary payload without notice.

### composer-submit-draft-paste-D6 — Per-session draft persistence/restoration is absent (medium; newly classified after fleet45; residual at exact candidate)

Oracle drafts are semantic per-Session documents persisted under the conversation store and survive session switches/reloads. Candidate installs session runtime without reading/writing any draft store, renders whatever text is in the single resident composer, hard-codes `draft_rev: 0` at main.rs:18885, and never uses the converted u125a store. Starting a new session explicitly clears prior text; switching sessions carries the same text rather than restoring each session draft; reload has no restoration path.

Reproduction: Type different unsent drafts in two Sessions and switch between them, or type a draft and reload the app.; Oracle restores the correct per-Session draft; candidate either carries the one resident editor text across Sessions, clears it for a new session, or loses it on reload.

## Pass/fail matrix

See `pass-fail-matrix.json` for the machine-readable rows. Narrow static passes do not offset the six fail rows: local echo exists, repeated ordinary Enter is gated, CRLF/CR paste normalization exists, and exact-match replacement cuts undo, but the immutable in-flight document, paste sanitization/binary payload intake, command failure transaction, and per-session draft persistence requirements still fail.

## Evidence index

- `static-analysis.json`: mechanical checks, exact positions, file hashes, fleet54 delta.
- `excerpts/candidate-*.txt` and `excerpts/oracle-*.txt`: exact line-numbered source evidence.
- `logs/fleet54-to-candidate-main-relevant-diff-lines.txt`: one context-only `composer_draft_text` line adjacent to user-question rendering; `logs/fleet54-to-candidate-main-relevant-added-removed-lines.txt` is empty, confirming no relevant added/removed main.rs logic line.
- `binary-verification.json`: manifest/commit/hash/mtime verification.
- `runtime-results.json` and `runtime-input-assessment.json`: runtime blocked before launch; no session log, screenshots, or input events exist for this lane.
- `runtime-lock-blocker.json`: owner/pid/process state for the pre-existing shared runtime lock. This lane did not delete or steal it and did not launch a process.
- `logs/commands-executed.jsonl`: exact timestamped static git invocations and exit codes.
- `commands.txt`: exact validation command inventory.
