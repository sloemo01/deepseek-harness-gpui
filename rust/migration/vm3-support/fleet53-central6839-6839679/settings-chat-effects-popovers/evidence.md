# fleet53 settings-chat-effects-popovers evidence

- Lane: `settings-chat-effects-popovers`
- Exact central candidate: `6839679c8d6163bd9a392e397c242a1b385b661f` (commit date 2026-11-29 02:48:41 -0800)
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at clean `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; relevant oracle files have no working-tree modifications (`static/oracle-identity.json`).
- Scope: Appearance/permission/settings popovers, copy/order/persistence, and chat effects.
- Validation mode: immutable exact-candidate static/oracle comparison. Candidate reads use `git show 6839679c8d6163bd9a392e397c242a1b385b661f:path` / `git grep 6839679c8d6163bd9a392e397c242a1b385b661f` only. No product source, branch, commit, or PR was modified.

## Verdict

**FAIL — 19 open parity defects.** Fresh extraction at the exact candidate revalidates the defects rather than copying fleet52 conclusions. The complete diff from fleet52 candidate `c9ff5b7565c004d124b2c523119c712b01256938` to this candidate touches backend/API/preset/CLI files only; every scoped GPUI settings/chat/permission/theme file in `static/scoped-blob-equality-extended.json` is byte-identical. Central 6839679c therefore fixes none of the scoped residuals and introduces no new scoped static regression found by this lane.

Important nuance: `rust/crates/client/ui-chat/src/units/u115a/view.rs` does contain a presentation-policy-aware `render_chat` implementation. It is still not the production GPUI transcript path: `rust/apps/dsh-gpui/src/main.rs:110-114` imports `u115a::transcript`, exact grep finds `render_chat(` only at its definition in `view.rs:1803`, and `ChatChrome` occurs only inside `view.rs` (`static/production-wiring.json`). Production rows are assembled at `main.rs:19776-19830` and rendered through `render_row_with_interactions` at `main.rs:20192-20199`. Thus D1-D3/D7 remain production residuals.

## Runtime provenance and serialization

- Manifest `/Users/devin/dsh-fleet53-runtime/build-manifest.json` is present, exact `candidate_commit` `6839679c8d6163bd9a392e397c242a1b385b661f`, built at `2026-11-29T10:56:56.692688+00:00` (`runtime/binary-verification.json`).
- Verified before any launch attempt: `dsh` sha256 `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`, size 59119360; `dsh-gpui` sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`, size 59335328. Both sha256/size pairs match exactly.
- Provenance caveat: visible compile-output mtimes are `2026-11-29T10:54:18.657258Z` and `2026-11-29T10:54:23.669969Z`, while manifest copy mtimes are about two minutes later; this is recorded rather than hidden. No runtime behavior is inferred from the binaries.
- Runtime interaction status: **BLOCKED**. `/tmp/dsh53-runtime-lock` stayed continuously owned by other fleet53 lanes. This lane never acquired the lock, never launched a product process, captured no screenshots, and makes no runtime behavioral pass/fail claim (`runtime/runtime-observations.json`). A short mkdir waiter was killed before acquisition to avoid lock leakage.

## Mechanical copy/order validation

Fresh exact-candidate comparison against the clean oracle checkout:

- `chat-settings-diff.json`: 22 keys × 8 locales, 0 diffs.
- `theme-diff.json`: 25 keys × 8 locales, 0 diffs.
- `shortcuts-diff.json`: 56 keys × 8 locales, 0 diffs.
- `actioncards-diff.json`: 5 keys × 8 locales, 0 diffs.
- `sessionlog-diff.json`: 4 keys × 8 locales, 0 diffs.
- `permission-diff.json`: 12 keys × 8 locales, 0 diffs.
- `permission-access-diff.json`: current-session permission popup copy, 0 diffs.
- `enterbehavior-diff.json`: 4 keys × 8 locales, 0 diffs.
- `locale-diff.json`: Settings General has 70 Rust keys vs 65 oracle keys in every locale. The five extra keys per locale are `general.group.general`, `general.group.display`, `general.group.interaction`, `general.group.data`, and `general.group.updates`: 40 direct copy diffs total (F53-SCE-D18).
- Row order/composition: FAIL (`row-order.json`). Oracle slot order is Permission (-20), Language (0), Appearance (10), Font size (11), Transcript (12), Developer tools (15), Shortcuts (16), Link opening (17), Composer Enter (20), Performance (30), Action cards (40), Session log (90), Desktop channel (95), Current version (100). Candidate emits five non-oracle group headings, puts Language/Appearance/Font in a Preferences group before the display group containing Permission, orders Enter before Link opening and Shortcuts, and places Performance inside display (F53-SCE-D19).
- Internal transcript option order remains correct: Compact/Standard/Detailed/Verbose, completion/next-input, all/final.

## Fleet overlap classification at 6839679c

- F45-SCE-D1/D2/D3: **residual** — saved transcript/collapse/folded-replies values mirror only the Settings row; production GPUI row construction has no policy input. The unwired policy-aware renderer does not alter production.
- F45-SCE-D4: **changed-but-residual** — inner assistant Markdown paragraphs use `typography.markdown_base`, but user bubbles and outer assistant rows remain fixed at 14px.
- F45-SCE-D5: **changed-but-residual** — fenced code uses configured family/size in the Chat Markdown adapter, but inline code receives only a background highlight; primitive fallback remains hardcoded monospace.
- F45-SCE-D6: **residual** — comma-separated fallback families still collapse to the first family.
- F45-SCE-D7: **changed-but-residual** — the Markdown adapter can accept a link handler, but production assistant rows still pass `None`.
- F45-SCE-D8: **residual** — oracle-optimistic shared values are absent for transcript/link/performance/Enter consumers; Enter only relabels row-local state while the composer reads authoritative Host state.
- F45-SCE-D9: **residual** — transcript and Enter writes bypass the revisioned helper and omit `expectedRevision`.
- F45-SCE-D10: **residual** — production GPUI/client-scope grep has no `popupSelect` or `command.decorate`; `/permission` remains a generic command claim.
- F45-SCE-D11: **changed-but-residual** — modal controls are focusable and Escape is handled by the picker, but there is still no oracle modal layer providing autofocus, Tab containment, or prior-focus restoration.
- F45-SCE-D12/D13: **residual** — compact remains hardcoded false; permission errors still appear as a sibling below the picker row (`main.rs:18054-18062`).
- Fleet50 D14-D17: **residual** at 6839679c.
- Fleet51 D18-D19: **residual** at 6839679c.
- Fleet52 parity: all scoped blobs are unchanged (`static/scoped-blob-equality-extended.json`); no new 6839679c-specific scoped static defect found.

## Exact defect evidence

The full machine-readable list is `defects.json`; the pass/fail matrix is `pass-fail-matrix.json`. Key immutable anchors:

1. **F53-SCE-D1/D2/D3:** `main.rs:7717-7738,7830-7852` mirrors `transcriptView`, `collapseTiming`, and `foldedReplies` only into Settings row state. Production filtering/grouping at `main.rs:19776-19830` and expansion at `main.rs:20042-20088` use turn facts/manual toggles only. Oracle requires preferences in `packages/client/ui-chat/src/client/presentation-policy.ts:7-85` and wires them at `apply.ts:190-195`. Production wiring proof: `static/production-wiring.json`.
2. **F53-SCE-D4:** user bubble typography is fixed 14/22 at `ui-chat/.../transcript.rs:1870-1880`; assistant outer rows are fixed 14/24 at `transcript.rs:1918-1926`. Oracle publishes/consumes content font size through `theme-presenter.ts:81-96`, `UserMessageBubble.module.css:6`, and `gradient-shadow-text.css:90-104`.
3. **F53-SCE-D5:** inline code receives only background at `markdown_view.rs:45-54`; fenced code is partially remediated at `markdown_view.rs:234-260`; primitive fallback hardcodes monospace at `ui-primitives/.../markdown.rs:686,741,1041`. Oracle maps code to configured family/size (`gradient-shadow-text.css:174-182`).
4. **F53-SCE-D6:** `configured_family` at `main.rs:8012-8024` does `.split(',').next()` and discards fallback families.
5. **F53-SCE-D7:** production assistant rows call `markdown_document(text, None, cx)` at `transcript.rs:1924-1926`; oracle routes links according to Link opening at `apply.ts:174-188,300-305`.
6. **F53-SCE-D8/D9:** transcript and Enter callbacks directly spawn positional `settings/mutate` RPCs at `main.rs:6005-6044`; link/performance use `persist_setting` but do not publish oracle-optimistic shared state at `main.rs:18252-18303`; composer behavior reads authoritative state at `main.rs:19073`. The revision-capable helper exists at `main.rs:7862-7874` but transcript/Enter bypass it. Oracle optimistic semantics are in `transcript-view.ts:42-65`, `apply.ts:180-185`, `performance-usage.ts`, and `submission-policy.ts`; revision fencing is in `config-form.ts:129-134`.
7. **F53-SCE-D10:** exact production-scope grep finds no `popupSelect`/`command.decorate` (`logs/static-grep.txt`); `/permission` is only a generic command claim at `main.rs:19020-19037`. Oracle decoration is `packages/client/ui-permission-presets/src/client/index.ts:186-201`.
8. **F53-SCE-D11:** risk dialog structure exists at `ui-permission-presets/.../view.rs:593-799`; keyboard/focus is picker-level at `view.rs:447-492` and controls are focusable at `view.rs:231-293`, but there is no oracle modal layer (`useModalLayer.ts:62-110`) supplying containment/restoration.
9. **F53-SCE-D12:** compact rendering exists in `view.rs:396-432`, but both session picker constructions pass `compact: false` (`main.rs:6079-6085,6924-6931`).
10. **F53-SCE-D13:** permission errors are appended as a separate sibling below the row (`main.rs:18025-18063`); oracle replaces the row description in-place (`PermissionRow.tsx:58-72`).
11. **F53-SCE-D14:** Link opening and Performance use click-to-cycle `settings_button` (`main.rs:17309-17335,18248-18308`) instead of oracle `PreferenceRow` option popovers (`LinkOpeningRow.tsx:35-45`, `PerformanceUsageRow.tsx:37-44`, `PreferenceRow.tsx:19-56`).
12. **F53-SCE-D15/D16:** language is mouse-only (`main.rs:18066-18160`); transcript selectors are focusable/click-only with outside dismissal but no key handlers (`transcript_view_row.rs:164-263`); Enter is focusable/click-only and lacks outside dismissal (`enter_behavior.rs:95-180`). Oracle `Menu` keyboard/outside semantics are documented at `Menu.tsx:105-135`.
13. **F53-SCE-D17:** font-family rows are static text containers at `ui-theme/.../rows.rs:256-315`; oracle rows are editable inputs that normalize/commit on blur/Enter (`FontFamilyRow.tsx:35-64`).
14. **F53-SCE-D18/D19:** Settings General has five non-oracle group labels per locale and the grouped/reordered composition at `main.rs:17960-17983,18162-18174,18230-18271,18341-18346`; see `locale-diff.json` and `row-order.json`.

Small exact source/oracle excerpts are under `excerpts/`; mechanical input equality/diff evidence is under `static/` and the root JSON files.

## Artifact hygiene and temp cleanup

- No binaries, node_modules, payload caches, `.tmp` extraction trees, target dirs, or large runtime state were copied into artifacts.
- Static extraction temp `/tmp/dsh53-settings-chat-effects-static` was removed by `generate_static.py`.
- No runtime isolated roots or product process trees were created by this lane.
