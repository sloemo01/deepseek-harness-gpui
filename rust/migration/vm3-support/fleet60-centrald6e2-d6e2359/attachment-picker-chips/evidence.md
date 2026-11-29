# fleet60 lane `attachment-picker-chips` — exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200

## Verdict

**FAIL — 11 defects residual, 0 fixed, 0 new, 0 stale; 12/12 lane surfaces fail.**

The failure classification is exact-candidate evidence, not a fleet58 copy:

- `d6e23593` is docs-only after `4a8572812`: `git diff --name-only 4a8572812 d6e23593 -- rust` is empty (`docs-only-crosscheck.txt`).
- Against fleet58 `725e33f2`, only 19 rust files changed; among this lane's 121 inspected files, only `rust/apps/dsh-gpui/src/main.rs` changed (`static-comparison.json`).
- Every lane behavior function in that file — intake, upload spawn, removal, retry, clear/pending/prompt projection, command picking/menu, projection sync, image limits, session reconciliation — has a whitespace-normalized fingerprint identical to fleet58 (`function-fingerprints.json`).
- The actual `main.rs` delta is confined to Browser storage/session ownership, Appearance-card tests, and one Browser import (`main-rs-fleet58-to-candidate.diff`). The post-fleet58 Browser storage, Appearance, permission/runtime-context, terminal, workspace-review, login-shell, and docs work does not alter the composer attachment consumer.
- The TypeScript oracle is clean and remains at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`oracle-verification.json`).

## Runtime freshness / serialization

Fresh binary evidence is in `binary-verification.json`:

- manifest candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200` — match
- manifest built at: `2026-11-29T15:20:18.665153+00:00`
- `/Users/devin/dsh-fleet60-runtime/dsh`: sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a` — match
- `/Users/devin/dsh-fleet60-runtime/dsh-gpui`: sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892` — match
- runtime-copy sizes and mtimes match the manifest to the second; target-dir cross-check hashes also match.

No GUI/runtime process was launched by this lane. `/tmp/dsh60-runtime-lock` was continuously owned by other fleet60 lanes at every poll (`runtime-lock-polls.json`): runtime-smoke-version-preview, plugin-install-activate-residual, file-rwe-tools-residual, then bash-jobs-lifecycle-residual. The lock was never stolen. Consequently there are no new screenshots and no launch/screenshot timestamps. This is **not** a blocked verdict: the exact candidate source contains behavior-decisive mismatches with the unchanged oracle, and the lane-relevant implementation is mechanically unchanged from the exact fleet58 baseline.

## Exact residual defects

See `defects.json` for machine-readable detail and reproduction steps.

1. **APC-001 residual — pathful non-image files upload as chips; directories vanish.** Oracle `apply.ts:498-538` turns pathful non-images into `ReferenceInsert` mentions and handles directories. Candidate `main.rs:13211-13245` pushes every non-directory path as `NativeComposerAttachment` and starts upload; `main.rs:13212-13214` silently skips directories. Exact grep finds no `ReferenceInsert` in the GPUI composer path.
2. **APC-002 residual — File slash action/native picker absent.** Oracle registers File at `apply.ts:302-310`, binds picker availability at `facade.ts:738-760` and `view-binding.ts:109-117`. Candidate has no picker binding or picker invocation (`candidate-line-scan.txt`); `pick_command_candidate` only inserts/executes slash text.
3. **APC-005 residual — removal does not cancel upload.** Oracle aborts the operation controller (`service.ts:508-523`). Candidate removal is retain-by-id only (`main.rs:13294-13299`), while both upload calls pass `None` for the supported cancellation parameter (`main.rs:1462`, `1473`).
4. **APC-007 residual — no next-paint/onRetire/abandon settlement.** Oracle `service.ts:303-310` awaits paint, serializes, and abandons the echo on failure. Candidate registers with `on_retire: None` (`main.rs:1701`) and reads inline image bytes later (`main.rs:1753`) without an abandon path.
5. **APC-008 residual — prompt/cancel access hardcoded.** Oracle reads `useAccess('session/prompt')` and `useAccess('session/cancel')` (`InputBar.tsx:63-65`). Candidate hard-codes both denials false (`main.rs:19166-19167`).
6. **APC-009 residual — File row presentation incomplete/dead.** Candidate orders a `file` row in Add but excludes it from localized label/description and glyph matches (`main.rs:12840-12857`, `12951-12958`); oracle uses localized `input.file` and paperclip (`apply.ts:304-309`).
7. **APC-010 residual — refusal/failure reasons never reach exact chip states.** Candidate collapses errors to strings, projects `refusal=None`, makes every failure retryable, and always uses `file.stillUploading` for upload-held copy; oracle carries typed reasons, refusal tooltip/pinning, non-retry state, and exact failure copy.
8. **APC-011 residual — preview focus mismatch.** Oracle `ImageLightbox.tsx:40-53` focuses close initially, traps Tab, restores opener focus. Candidate focuses the container (`view.rs:321`, `1399`) and handles only Escape; no Tab trap exists.
9. **APC-012 residual — `fileUploads/upload` access not enforced.** Oracle reads `useAccess('fileUploads/upload')` (`InputBar.tsx:65`). Candidate derives upload/file-intake availability only from session/subagent state (`main.rs:19168-19169`) and never consults that endpoint in the GPUI composer.
10. **APC-014 residual — external-path drops bypass live admission gates.** Oracle `intakeFiles` returns for upload denial, locked state, machine busy, noncontinuable child, or missing addFiles (`InputBar.tsx:244-277`). Candidate hero/docked `ExternalPaths` handlers call `intake_composer_paths` directly (`main.rs:19986-19991`, `20545-20550`), and that function lacks locked/machineBusy/upload-denied/addFiles gates.
11. **APC-015 residual — no upload concurrency queue.** Oracle queues uploads and pumps at most the configured concurrency (`service.ts:448-459`). Candidate starts one independent spawned upload per accepted path (`main.rs:13237-13245`) and has no queue owner.

## Pass/fail matrix

`pass-fail-matrix.json`: 0 pass / 12 fail. Surfaces cover picker row, pathful files, directories, cancellation, concurrency, live admission gates, access states, refusal states, preview focus, File row presentation, and submission paint/retire lifecycle.

## Artifact guide

- `defects.json` — machine-readable defects, oracle/candidate refs, reproductions, classification.
- `pass-fail-matrix.json` — exact UI surface matrix.
- `static-comparison.json` — per-lane-file sha256 comparison fleet58→candidate.
- `function-fingerprints.json` — normalized exact function fingerprints fleet58 vs candidate.
- `main-rs-fleet58-to-candidate.diff` — complete main.rs delta.
- `candidate-line-scan.txt` — positive anchors and negative picker/cancellation/access grep.
- `docs-only-crosscheck.txt` — d6e docs-only crosscheck after 4a8572812.
- `oracle-verification.json` — oracle head/cleanliness and file hashes.
- `binary-verification.json`, `build-manifest-copy.json` — runtime freshness evidence.
- `runtime-lock-polls.json` — serialization evidence.
- `excerpts/` — small exact candidate and oracle source excerpts with line numbers.
