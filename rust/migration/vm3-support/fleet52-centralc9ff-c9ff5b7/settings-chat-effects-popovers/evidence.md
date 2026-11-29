# fleet52 settings-chat-effects-popovers evidence

- Lane: `settings-chat-effects-popovers`
- Exact central candidate: `c9ff5b7565c004d124b2c523119c712b01256938` (`gpui-rust-rewrite` snapshot; commit date 2026-11-29 01:55:39 -0800)
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at clean `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; relevant oracle files have no working-tree modifications (`static/oracle-identity.json`).
- Scope: Appearance/permission/settings popovers, copy/order/persistence, and chat effects.
- Validation mode: immutable exact-candidate static/oracle comparison plus serialized fresh-binary runtime attempt. No product source, branch, commit, or PR was modified. Candidate reads use `git show c9ff5b7565c004d124b2c523119c712b01256938:path`/`git grep <commit>` only.

## Verdict

**FAIL — 19 open parity defects.** The exact scoped GPUI files are byte-identical to fleet51 candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (`static/scoped-blob-equality-fleet51.json`), and fresh exact-candidate extraction reconfirmed the defects rather than copying fleet51 conclusions. Central c9ff5b75 did not fix the scoped residual defects. It also retains the fleet51 Settings General grouping/order and group-copy regressions. No new c9ff5b75-specific scoped static regression was found.

## Runtime provenance and serialization

- Manifest `/Users/devin/dsh-fleet52-runtime/build-manifest.json` is present, exact `candidate_commit` `c9ff5b7565c004d124b2c523119c712b01256938`, built at `2026-11-29T09:59:45.796335+00:00`.
- Verified before any launch (`runtime/binary-verification.json`):
  - `dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, size 58411904, mtime `2026-11-29T09:59:45Z` — match.
  - `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, size 59335840, mtime `2026-11-29T09:59:45Z` — match.
- Runtime interaction status: **BLOCKED** — `/tmp/dsh52-runtime-lock` remained continuously owned by other fleet52 lanes. This lane never acquired the lock, never launched a product process, captured no screenshots, and makes no runtime behavioral pass/fail claim. Binary freshness itself was verified before the attempt. Machine record: `runtime/runtime-observations.json`; wait log: `runtime/actions.jsonl`.

## Mechanical copy/order validation

Fresh extraction and comparison at exact candidate, against the clean oracle checkout:

- `chat-settings-diff.json`: 22 keys × 8 locales, 0 diffs.
- `theme-diff.json`: 25 keys × 8 locales, 0 diffs.
- `shortcuts-diff.json`: 56 keys × 8 locales, 0 diffs.
- `actioncards-diff.json`: 5 keys × 8 locales, 0 diffs.
- `sessionlog-diff.json`: 4 keys × 8 locales, 0 diffs.
- `permission-diff.json`: 12 keys × 8 locales, 0 diffs.
- `permission-access-diff.json`: current-session permission popup copy, 0 diffs.
- `enterbehavior-diff.json`: 4 keys × 8 locales, 0 diffs.
- `locale-diff.json`: Settings General has 70 Rust keys vs 65 oracle keys in every locale. The five extra keys per locale are `general.group.general`, `general.group.display`, `general.group.interaction`, `general.group.data`, and `general.group.updates`: 40 direct copy diffs total (F52-SCE-D18).
- Row order: FAIL (`row-order.json`). The oracle order is Permission (-20), Language (0), Appearance (10), Font size (11), Transcript (12), Developer tools (15), Shortcuts (16), Link opening (17), Composer Enter (20), Performance (30), Action cards (40), Session log (90), Desktop channel (95), Current version (100). Candidate instead emits group headings, puts Language/Appearance/Font in a Preferences group before Permission, orders Enter before Link opening and Shortcuts, and distributes rows across non-oracle groups (F52-SCE-D19).
- Internal transcript option order is correct: Compact/Standard/Detailed/Verbose, completion/next-input, all/final (`rust/crates/client/ui-core/src/chat/settings.rs:15-28,41-54,75-97` vs oracle `packages/client/ui-chat/src/chat-settings.ts:15-36`).

## Fleet45 overlap classification at c9ff5b75

- F45-SCE-D1/D2/D3: **residual** — the saved transcript/collapse/folded-replies values still mirror only the Settings row; the production GPUI transcript assembly still derives row grouping/disclosure only from turn facts and manual toggles.
- F45-SCE-D4: **changed-but-residual** — inner assistant Markdown paragraphs now use `typography.markdown_base`, but user bubbles and the outer assistant row remain fixed at 14px.
- F45-SCE-D5: **changed-but-residual** — fenced code now uses configured family/size in the Chat Markdown adapter, but inline code still receives only a background highlight; primitive fallback remains hardcoded monospace.
- F45-SCE-D6: **residual** — comma-separated fallback families still collapse to the first family.
- F45-SCE-D7: **changed-but-residual** — the Markdown adapter can accept a link handler, but production assistant rows still pass `None`.
- F45-SCE-D8: **residual** — oracle-optimistic shared values are still absent for transcript/link/performance/Enter consumers; Enter only relabels its row locally while the composer reads authoritative Host state.
- F45-SCE-D9: **residual** — transcript and Enter writes still bypass the revisioned helper and omit `expectedRevision`.
- F45-SCE-D10: **residual** — production GPUI/client-scope grep has no `popupSelect` or `command.decorate`; `/permission` remains a generic command claim.
- F45-SCE-D11: **changed-but-residual** — modal controls are focusable and Escape is handled by the picker, but there is still no oracle modal layer providing autofocus, Tab containment, or prior-focus restoration.
- F45-SCE-D12/D13: **residual** — compact remains hardcoded false; permission errors still appear as a sibling below the picker row.
- F45 permission catalog availability/menu structure/copy/outside-dismissal: no static regression found; runtime confirmation at c9ff5b75 depends on the serialized runtime result recorded in `result.json`.
- Fleet50 D14-D17: **residual** at c9ff5b75.
- Fleet51 D18-D19: **residual** at c9ff5b75.
- New c9ff5b75-specific scoped defects: **none found** in static comparison.

## Exact-candidate defect evidence

The full machine-readable list is `defects.json`; the pass/fail matrix is `pass-fail-matrix.json`. Key immutable anchors:

1. **F52-SCE-D1/D2/D3:** `rust/apps/dsh-gpui/src/main.rs:7717-7738,7830-7852` reads `transcriptView`, `collapseTiming`, and `foldedReplies` only into Settings row state. Production filtering/grouping at `main.rs:19776-19830` and expansion at `main.rs:20042-20088` use turn facts/manual toggles only. Oracle requires the preferences in `packages/client/ui-chat/src/client/presentation-policy.ts:7-85` and wires them to renderers at `apply.ts:190-195`.
2. **F52-SCE-D4:** user bubble typography is fixed 14/22 at `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1870-1880`; assistant outer rows are fixed 14/24 at `transcript.rs:1918-1926`. Inner Markdown partially scales at `markdown_view.rs:267-272`. Oracle publishes/consumes content font size through `theme-presenter.ts:81-96` and `gradient-shadow-text.css:90-104`.
3. **F52-SCE-D5:** inline code receives only background at `markdown_view.rs:45-54`; fenced code is partially remediated at `markdown_view.rs:234-260`; primitive fallback hardcodes monospace at `ui-primitives/.../markdown.rs:686,741,1041`. Oracle maps code to configured family/size (`gradient-shadow-text.css:174-182`).
4. **F52-SCE-D6:** `configured_family` at `main.rs:8012-8024` does `.split(',').next()` and discards fallback families.
5. **F52-SCE-D7:** production assistant rows call `markdown_document(text, None, cx)` at `transcript.rs:1924-1926`; oracle routes links according to Link opening at `apply.ts:300-305`.
6. **F52-SCE-D8/D9:** transcript and Enter callbacks directly spawn positional `settings/mutate` RPCs at `main.rs:6005-6044`; link/performance use `persist_setting` but do not publish oracle-optimistic shared state at `main.rs:18252-18303`; composer behavior reads authoritative state at `main.rs:19073`. The revision-capable helper exists at `main.rs:7862-7874` but transcript/Enter bypass it. Oracle optimistic semantics are in `transcript-view.ts:42-65`, `performance-usage.ts:29-32`, `apply.ts:180-185`, `submission-policy.ts:71-74`, and revision fencing in `config-form.ts:129-134`.
7. **F52-SCE-D10:** exact production-scope grep finds no `popupSelect`/`command.decorate` (`logs/static-grep.txt`); `/permission` is only a generic command claim at `main.rs:19020-19037`. Oracle decoration is `packages/client/ui-permission-presets/src/client/index.ts:186-201`.
8. **F52-SCE-D11:** risk dialog structure exists at `ui-permission-presets/.../view.rs:593-799`; keyboard/focus is picker-level at `view.rs:447-492` and controls are focusable at `view.rs:231-293`, but there is no oracle modal layer (`useModalLayer.ts:62-110`) supplying containment/restoration.
9. **F52-SCE-D12:** compact rendering exists in `view.rs:396-432`, but both session picker constructions pass `compact: false` (`main.rs:6079-6085,6924-6931`).
10. **F52-SCE-D13:** permission errors are appended as a separate sibling below the row (`main.rs:18025-18063`); oracle replaces the row description in-place (`PermissionRow.tsx:58-72`).
11. **F52-SCE-D14:** Link opening and Performance use click-to-cycle `settings_button` (`main.rs:17309-17335,18248-18308`) instead of oracle `PreferenceRow` option popovers (`LinkOpeningRow.tsx:35-45`, `PerformanceUsageRow.tsx:37-44`, `PreferenceRow.tsx:19-56`).
12. **F52-SCE-D15/D16:** language is mouse-only (`main.rs:18066-18160`); transcript selectors are focusable/click-only with outside dismissal but no key handlers (`transcript_view_row.rs:164-263`); Enter is focusable/click-only and lacks outside dismissal (`enter_behavior.rs:95-180`). Oracle `Menu` keyboard/outside semantics are documented at `Menu.tsx:105-135`.
13. **F52-SCE-D17:** font-family rows are static text containers at `ui-theme/.../rows.rs:256-315`; oracle rows are editable inputs that normalize/commit on blur/Enter (`FontFamilyRow.tsx:35-64`).
14. **F52-SCE-D18/D19:** Settings General has five non-oracle group labels per locale and the grouped/reordered composition at `main.rs:17960-17983,18162-18174,18230-18271,18341-18346`; see `locale-diff.json` and `row-order.json`.

Small exact source/oracle excerpts are under `excerpts/`; mechanical input equality/diff evidence is under `static/` and the root JSON files.

## Artifact hygiene and temp cleanup

- No binaries, node_modules, payload caches, `.tmp` extraction trees, target dirs, or large runtime state were copied into artifacts.
- Static extraction temp `/tmp/dsh52-settings-chat-effects-static` was removed by `generate_static.py`.
- Runtime isolated roots are under `/tmp/dsh52-settings-chat-effects-runtime` and are removed by `runtime/validate_runtime.py` in its `finally` block when a run occurs.
