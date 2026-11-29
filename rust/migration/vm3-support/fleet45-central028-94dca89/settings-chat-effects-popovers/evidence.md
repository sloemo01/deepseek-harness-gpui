# fleet45 settings-chat-effects-popovers evidence

- Lane: `settings-chat-effects-popovers`
- Exact candidate: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation` / central028 integration; commit date 2026-11-28 21:51:08 -0800)
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at clean `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (2026-11-22)
- Evidence generated: 2026-11-29T06:10Z, then updated if runtime completes
- Scope: Appearance/permission/settings popovers, copy/order/persistence, and chat effects.
- Validation mode: exact-candidate static/oracle comparison plus serialized manifest-verified runtime attempt. No product files were edited; the Rust checkout remained at unrelated HEAD `57a22bc1c9747bb065bf72aa8a7435697f503641` and all candidate reads used `git show`/`git grep` at the exact commit.

## Verdict

**FAIL — 13 open parity defects.** Copy and row-order validation are clean, the fleet44 permission popover structural fixes remain fixed, and the fleet44 runtime permission-catalog 404 is fixed at this candidate. However, every scoped Rust UI crate implicated in the remaining fleet44 static defects is byte-identical at this candidate; the only scoped `dsh-gpui` delta is the unrelated model-picker integration (166 added lines in `main.rs` plus one dependency). Transcript/collapse/folded-replies settings still do not drive production GPUI transcript presentation, font/link effects remain broken, optimistic/revision semantics differ, `/permission` popupSelect is absent, and compact/error/modal-focus permission gaps remain.

## Runtime provenance and serialization

- Manifest `/Users/devin/dsh-fleet45-runtime/build-manifest.json` is present, exact `candidate_commit` `94dca89161d346718661593dcac0d0b06be36273`, built at `2026-11-29T06:01:22.763363+00:00`.
- Verified before any launch:
  - `dsh` sha256 `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`, size 59586688, mtime `2026-11-29T06:01:22Z` — match.
  - `dsh-gpui` sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, size 58362464, mtime `2026-11-29T06:01:22Z` — match.
  - Machine record: `runtime/binary-verification.json`.
- First runtime attempt waited legitimately for `/tmp/dsh45-runtime-lock`, acquired it at `2026-11-29T06:10:02Z`, but the reused driver had a lane-script cwd bug (`runtime/workspace` did not exist), so it released the lock immediately without launching a product process. Evidence: `runtime/actions-attempt1-cwd-error.jsonl`, `runtime/runner-attempt1-cwd-error.err`. This was a validation harness error, not product evidence; no lock was stolen.
- The corrected second attempt acquired the lock at `2026-11-29T06:11:57Z`, launched pid 34006 at `06:11:57Z`, backend was Ready at `06:11:58Z`, and screenshots ran `06:12:09Z..06:12:17Z`; lock released `06:12:19Z`. `runtime/01-settings-general.png` visibly shows the Settings permission selector as `Workspace Write` (not `Unavailable` plus HTTP 404), so fleet44 D14 is **fixed**. The first-run Preview Notice still intercepted menu clicks, so menu/risk interaction in that attempt is inconclusive; `02` and `03` are byte-identical. Full machine record: `runtime/runtime-observations.json` and `runtime/actions-attempt2-overlayed.jsonl`.
- A third attempt pre-seeds the isolated `ui-settings-general.welcomeNoticeVersion` acknowledgement to suppress the first-run mask and test the menu itself. It is serialized behind `/tmp/dsh45-runtime-lock`; if `runtime/runtime-observations.json` still names `attempt2-overlayed`, that interaction remains blocked rather than failed.

## Mechanical copy/order validation

Fresh extraction and comparison at exact candidate, against the clean oracle checkout:

- `locale-diff.json`: 65 keys × 8 locales, 0 diffs (`settings` shell/general namespace).
- `chat-settings-diff.json`: 22 keys × 8 locales, 0 diffs.
- `theme-diff.json`: 25 keys × 8 locales, 0 diffs.
- `shortcuts-diff.json`: 56 keys × 8 locales, 0 diffs.
- `actioncards-diff.json`: 5 keys × 8 locales, 0 diffs.
- `sessionlog-diff.json`: 4 keys × 8 locales, 0 diffs.
- `permission-diff.json`: 12 keys × 8 locales, 0 diffs.
- `enterbehavior-diff.json`: 4 keys × 8 locales, 0 diffs.
- Aggregate: `copy-diff-summary.json`, all zero-diff.
- Row order: PASS (`row-order.json`), exact sequence Permission → Language → Appearance → Font → Transcript rows → Developer tools → Keyboard shortcut → Link opening → Enter behavior → Performance usage → Action cards → Session log → Desktop channel → Current version, matching oracle slot orders.

## Fleet44 overlap classification

- Copy/order rows: **still fixed/pass** — fresh zero-diff mechanical extraction above.
- Permission outside dismissal: **still fixed/pass** — exact candidate `rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:528-530` uses outside-pointer dismissal; oracle `packages/client/ui-primitives/src/Menu.tsx` owns the same behavior.
- Permission menu glyph/content shape: **still fixed/pass** — exact oracle SVG path data in `vector.rs:14-21`, compact rows at `view.rs:546-580`.
- Settings permission authoritative selected value: **still fixed/pass** — `view.rs:359-383`.
- Risk confirmation visual structure: **still fixed/pass visually** — `view.rs:593-799` has mask, centered dialog, warning glyph, acknowledgement checkbox, cancel/enable buttons. Behavioral modal-focus defect remains F45-SCE-D11.
- F44-SCE-D1 through D13: **residual** — all directly implicated crates/files are byte-identical, and exact-candidate inspection reconfirmed the same missing consumers/semantics. D8 is slightly refined: Enter behavior does locally relabel its row, but the shared composer preference still reads only accepted `settings_values`, so the oracle's immediate shared optimistic behavior is still absent.
- F44-SCE-D14: **fixed** — fresh verified-binary runtime shows `Workspace Write` in the Settings permission selector at `runtime/01-settings-general.png`; the fleet44 `Unavailable`/HTTP 404 state is gone. Menu opening itself remains unverified where noted because the first-run overlay intercepted attempt2 clicks.

## Exact-candidate defect evidence

The full machine-readable list is `defects.json`; pass/fail matrix is `pass-fail-matrix.json`. Key exact-candidate anchors:

1. **F45-SCE-D1/D2/D3:** `rust/apps/dsh-gpui/src/main.rs:7280-7301` reads `transcriptView`, `collapseTiming`, and `foldedReplies` only into the settings row. Production filtering at `main.rs:19738-19794` uses only `latest_completed_turn_start` plus manual toggles; row expansion at `main.rs:20031-20053` likewise has no policy input. Oracle requires the three preferences in `packages/client/ui-chat/src/client/presentation-policy.ts:7-23,25-85` and wires them at `apply.ts:190-195`.
2. **F45-SCE-D4:** user bubble typography is fixed 14/22 at `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1870-1880`; assistant rows are fixed 14/24 at `transcript.rs:1917-1925`. Primitive Markdown fallback body/table sizes are fixed at `ui-primitives/.../markdown.rs:850-870`. Oracle publishes `--dsh-content-font-size` through `theme-presenter.ts:89-90` and Markdown consumes it in `gradient-shadow-text.css:90-104`.
3. **F45-SCE-D5:** production delegates assistant Markdown to the primitive renderer (`markdown_view.rs:416-432`), whose highlighted/plain code blocks hardcode `monospace` and 12/13px sizes at `markdown.rs:516-524,573-581`; inline code also hardcodes `monospace` at `markdown.rs:875-882`. Oracle maps code blocks to `--dsh-code-font-size` (`gradient-shadow-text.css:174-182`).
4. **F45-SCE-D6:** `configured_family` at `main.rs:7591-7604` does `.split(',').next()` and discards every fallback after the first family, unlike oracle publication of the complete list (`theme-presenter.ts:92-95`).
5. **F45-SCE-D7:** production assistant rows call `markdown_document(text, None, cx)` at `transcript.rs:1917-1925`; `None` means no link handler reaches the primitive renderer. Oracle routes external links according to Link opening at `apply.ts:300-305`.
6. **F45-SCE-D8:** transcript selection callback only spawns `settings/mutate` (`main.rs:5666-5687`); Link opening and Performance rows compute/persist without updating shared local state (`main.rs:18084-18154`); composer Enter behavior reads authoritative settings at `main.rs:19039`. Oracle transcript/performance/link/enter policies publish locally before persistence (`transcript-view.ts:42-65`, `performance-usage.ts:29-32`, `apply.ts:180-185`, `submission-policy.ts:71-73`).
7. **F45-SCE-D9:** transcript and busyEnter calls pass only namespace and ops (`main.rs:5679-5686,5699-5705`) even though the wire projection supports `expectedRevision` (`main.rs:3758`). Oracle always supplies current/pending revision (`config-form.ts:129-134`).
8. **F45-SCE-D10:** exact-candidate grep finds no `popupSelect`/`command.decorate` integration under `rust/apps/dsh-gpui` or `rust/crates/client/ui-permission-presets` (`logs/static-grep.txt`). Oracle decorates `/permission` as `kind: 'popupSelect'` at `packages/client/ui-permission-presets/src/client/index.ts:186-201`.
9. **F45-SCE-D11:** risk dialog structure exists at `view.rs:593-799`, but there is no oracle modal layer implementing autofocus, Tab containment, Escape layer behavior, and focus restoration (`useModalLayer.ts:62-110`).
10. **F45-SCE-D12:** compact rendering exists in `view.rs:396-432`, but both session picker constructions pass `compact: false` (`main.rs:5744-5747,6529-6533`); oracle narrow-composer collapse is container-driven (`PermissionSelect.module.css:75-91`).
11. **F45-SCE-D13:** permission errors are appended as a separate sibling below the row (`main.rs:17878-17917`); oracle replaces the row description in-place (`PermissionRow.tsx:58-72`).
Small exact source/oracle excerpts are under `excerpts/`; mechanical input equality/diff evidence is under `static/`.

## Artifact hygiene and temp cleanup

- No binaries, node_modules, payload caches, extraction trees, target dirs, or large runtime state were copied into artifacts.
- Static extraction temp `/tmp/dsh45-settings-chat-effects-static` was removed after comparisons.
- Runtime isolated temp roots are removed by `runtime/validate_runtime.py` in its `finally` block. The first failed attempt also cleaned them.
