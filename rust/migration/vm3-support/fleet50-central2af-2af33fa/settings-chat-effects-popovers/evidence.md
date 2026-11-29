# fleet50 settings/chat/effects/popovers validation evidence

Candidate: `2af33fae601a4cfcadca2582fa313f4737286564`  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T09:08:21Z

## Method

- Rust candidate source was read only with `git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>`; the mutable parent checkout was not switched or edited.
- Oracle source was read from the clean TypeScript oracle `HEAD` (`4b399c39a6d1479cd84ca591b4d7c88e24d38a96`).
- Copy comparison is direct, not transitive: `generate_static.py` extracts immutable blobs, parses TS and Rust dictionaries, and writes one `*-diff.json` per surface.
- Runtime used only `/Users/devin/dsh-fleet50-runtime` artifacts described by `build-manifest.json` whose candidate commit is exact. Both sha256 and size matched before launch. The runner used atomic `mkdir /tmp/dsh50-runtime-lock`, wrote lane/pid ownership, killed its process tree, released the lock, and removed `/tmp/dsh50-settings-chat-effects-runtime` payload state.

## Passing evidence

1. **Copy:** all direct comparisons are zero-diff across zh/en/ja/es/fr/de/ru/pt: settings general 65 keys, chat settings 22, theme 25, shortcuts 56, action-card settings 5, session log 4, permission settings 12, permission access popup 17, Enter behavior 4. See `copy-diff-summary.json` and individual diff JSON files.
2. **General row order:** exact candidate static order matches oracle slot order. See `row-order.json`.
3. **Appearance/font/theme persistence:** candidate writes theme/font/language changes through `persist_settings_ops`, which reads the namespace revision and emits `expectedRevision`; user gestures apply local theme state immediately (`main.rs:7895-7945`, `7692-7703`).
4. **Permission static menu/copy/glyph basics:** permission menu has outside dismissal at `u147b/view.rs:528-530`, settings/access copy is zero-diff, and vector/glyph structure is present.
5. **Runtime menu visuals:** the exact-candidate binary showed Settings General rows, opened the permission menu, dismissed it on an outside pointer click, and showed the `Enable Full access?` confirmation. See `runtime/runtime-observations.json` and `runtime/01-settings-general.png` through `04-full-access-confirmation.png`.

## Defect summary

Seventeen open defects are machine-readable in `defects.json`:

- F50-SCE-D1..D3: transcript mode, collapse timing, and folded replies still do not affect production transcript filtering/grouping. A policy-aware `u115a/view.rs` implementation exists, but production `dsh-gpui` does not wire it.
- F50-SCE-D4..D6: content/code font settings still miss primary Markdown/code surfaces; fallback font lists collapse to the first family.
- F50-SCE-D7: assistant Markdown links still receive no setting-controlled click handler.
- F50-SCE-D8..D9: chat settings do not publish oracle-optimistic shared values, and transcript/Enter writes still omit revision fencing.
- F50-SCE-D10..D13: slash `/permission` popupSelect is absent; risk modal focus semantics, compact trigger mode, and error placement remain non-oracle.
- F50-SCE-D14..D17 (newly identified at fleet50, not claimed regressions): link/performance rows cycle instead of opening option popovers; custom settings popovers lack oracle keyboard/focus semantics; Enter menu lacks outside dismissal; font-family rows are static rather than editable inputs.

Fleet45/fleet47 overlap: D1-D13 cover the thirteen inherited defect areas. None is classified fixed at exact candidate `2af33fae`; several implementation details changed, but the user-visible/behavioral gaps remain residual. D14-D17 are newly documented evidence in this lane and are not asserted as regressions.

## Runtime evidence

- Binary build time: `2026-11-29T08:54:13.563823+00:00`.
- Hash verification: canonical capture log records `2026-11-29T09:04:07Z` in `runtime/actions.jsonl`; `runtime/binary-verification.json` additionally records a later exact-manifest re-verification at `2026-11-29T09:05:53Z`. Both matched sha256/size.
- Lock acquired: `2026-11-29T09:04:27Z`; released: `2026-11-29T09:04:47Z`.
- Launch: `2026-11-29T09:04:27Z`, pid 62474; screenshots: `09:04:38Z` through `09:04:46Z` (`runtime/actions.jsonl`).
- Result: **partial-pass**. Menu opening/outside dismissal/risk-modal visibility passed visually. The acknowledgement click coordinates were above the checkbox in the valid capture (`04`, `05`, and `06` hashes identical), so mutation persistence was not proven. A third coordinate-correction run failed to reopen Settings and was discarded; it is not used as evidence.
- Persistence scan found only seeded/default settings JSON. It is recorded as inconclusive, not as a mutation-persistence pass or failure.

## Key artifact index

- `result.json` — machine-readable final lane report.
- `defects.json` — exact defects, reproduction, oracle/candidate refs, fleet45 overlap.
- `pass-fail-matrix.json` — concise pass/fail/partial matrix.
- `copy-diff-summary.json`, `*-diff.json` — direct copy comparison.
- `row-order.json` — exact row order anchors.
- `static/defect-probes.json`, `logs/static-grep.txt` — mechanical source probes.
- `excerpts/` — line-numbered exact candidate/oracle source excerpts.
- `runtime/` — binary verification, launch/actions log, screenshots, runtime observations.
