# attachment-paste-drop-residual fleet58 central 725e33f2
Generated: 2026-11-29T14:32:19.084073+00:00

Status: **FAIL** (10 residual defects, all carried forward verbatim). Exact fresh `dsh-gpui`/`dsh` binaries were sha256-verified against the fleet58 manifest (`binary-verification.json`). GUI runtime was **blocked** by the serialization lock: `/tmp/dsh58-runtime-lock` was owned by lane `memory-base-light` (pid 44126, acquired 14:28:15Z) at first probe and lane `hero-session-list-visual` (pid 48650, acquired 14:29:55Z) at second probe; this lane never stole the lock and never launched any process. Static exact-candidate evidence is conclusive because **every lane-bearing file is byte-identical** to the fleet57 candidate whose behavior was already validated, and the only in-scope change (`main.rs` +261/-13) is exclusively the WebKit Browser sidebar embedding (`attach_webkit`), with zero attachment/paste/drop/upload/receipt/refusal/intake/clipboard logic lines in the diff.

## Runtime freshness and serialization

- Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b`
- Manifest/binary build time: `2026-11-29T14:26:27.184922+00:00`
- `dsh-gpui` sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, size 60798768 — matches manifest.
- `dsh` sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, size 62089632 — matches manifest.
- Launch time: none; screenshot time: none (lock never acquired).

## Mechanical freshness chain (fleet57 baseline → candidate)

- `file-hash-comparison.json`: byte-level sha256 comparison of all nine lane-bearing files at baseline `4265dcae` vs candidate `725e33f2`:
  - **identical**: `composer_view.rs` (paste), `u125a/file_intake.rs` (routing), `u121a/apply.rs` (classification), `u119c/input_bar.rs` (can_accept_drop), `u146a/view.rs` (chips/overlay/tooltip/wheel), `u146a/mod.rs` (wheel helper), `canonical_store.rs` (dedup/durability), `u167a/types.rs` (receipt types).
  - **changed**: `rust/apps/dsh-gpui/src/main.rs` — but the diff (21 hunks) contains **zero** lines matching intake/upload/receipt/paste/clipboard/ExternalPaths/is_dir/failure logic; the only `attach*` match is `attach_webkit` (WebKit browser sidebar). The functions `intake_composer_paths` and `import_external_paths` are **byte-identical** (extraction hashes `f91db1f8c51bef3f` / `91dd6a335f76984c` in both commits).
- This is mechanical revalidation at the exact candidate, not a copied fleet57 conclusion: every line number cited in `defects.json` was re-derived from `git show 725e33f2:path` at validation time (`candidate-line-scan.txt`).

## Candidate verification highlights (candidate-line-scan.txt)

- AP-1: `composer_view.rs:204` still reads only `cx.read_from_clipboard().and_then(|item| item.text())` — clipboard files/images never inspected.
- AP-2: zero production matches for `ComposerFileIntake`/`PasteEvent` in `rust/apps/dsh-gpui/src` at candidate.
- AP-3: only two composer-seat `on_drop::<gpui::ExternalPaths>`/`drag_over` handlers (main.rs:19934-19941, 20493-20500); no document-wide drop recognition; `u146a` drag state machine has no production drivers.
- AP-4: `main.rs:13192-13194` `if path.is_dir() { continue; }` — directories silently vanish; `classify_file_intake` has no production call site.
- AP-5: `u146a/view.rs:1235-1242` refusal text is hover `.tooltip` only; no click/tap pinning.
- AP-6: `canonical_store.rs:111-148` publish_object excerpt md5 `1c80b63ef9a3aca95031112eef8fa15d` — byte-identical to the fleet57-verified weak publication.
- AP-7: `u146a/view.rs:1299` `delta_y == 0. && delta_x != 0.` special case consumes pure-horizontal pans, contradicting both the crate's own `u146a/mod.rs` helper and the oracle.
- AP-8: **zero** occurrences of `can_accept_drop` in `main.rs`; intake has no machine-busy/upload-denied gate while the oracle (`apply.ts:498-503`, verified at oracle HEAD) rejects drops during adjudicating/submitting/sending.
- AP-9: `main.rs:1481-1482` discards typed upload failure (`error.message`/`error.to_string`); `failure: Option<String>` at 1372; `projection.refusal = None` at 13060; `file.stillUploading` copy at 13457.
- AP-10: `main.rs:13486` echo uses `id: attachment.receipt_id.clone().unwrap_or_default()` instead of the durable returned file reference.

## Oracle

- Oracle repo `/Users/devin/repos/deepseek-harness` HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (same as fleet57 baseline; oracle refs spot-verified verbatim: `keymap.ts:342-358`, `apply.ts:498-503`, `AttachmentRail.tsx:100-122`).

## Post-fleet57 candidate features reviewed for interaction

The fleet58 delta (live profile model sessions, Web permission plane, workspace pending approvals, typed sandbox rejections, reduced idle redraws, incremental streaming transcript updates, native workspace-change Web turns, changed-file cards/diffs, Think disclosure, worker readiness auth, tool ordering, WebKit sidebar) touches none of the paste/drop/dedup/chip/failure surfaces: the full repo diff `4265dcae..725e33f2` shows zero changed files under `rust/crates/client/ui-conversation`, `rust/crates/ui-prelude`, `rust/crates/client/ui-attachment`, `rust/crates/attachment`, `rust/crates/client/file-upload`.

## Pass/fail matrix

All 11 cases **fail** — see `pass-fail-matrix.json` (identical verdicts to fleet57 because the governing code is byte-identical).

| case | status | defect |
|---|---|---|
| paste.image.focused-composer | fail | AP-1 |
| paste.file.focused-composer | fail | AP-1 |
| paste.document-route | fail | AP-2 |
| drop.document-overlay | fail | AP-3 |
| drop.path-classification | fail | AP-4 |
| chip.refusal-pinning | fail | AP-5 |
| dedup.integrity-durability | fail | AP-6 |
| chip.rail-horizontal-wheel | fail | AP-7 |
| drop.machine-busy-gate | fail | AP-8 |
| failure.typed-reason-copy | fail | AP-9 |
| submit.echo-durable-ref | fail | AP-10 |
