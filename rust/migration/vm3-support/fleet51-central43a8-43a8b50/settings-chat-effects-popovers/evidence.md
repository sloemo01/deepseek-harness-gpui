# fleet51 settings/chat/effects/popovers validation evidence

Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T09:39:49Z

## Method

- Rust candidate source was read only through immutable objects (`git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>` and `git grep ... 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`); the parent checkout was not switched or edited.
- TypeScript oracle source was read from clean oracle `HEAD` (`4b399c39a6d1479cd84ca591b4d7c88e24d38a96`).
- `generate_static.py` performs direct oracle↔candidate copy extraction for all eight locales and writes one diff JSON per surface. It does not use fleet45 conclusions as evidence.
- Prior fleet45/fleet50 findings were used only as an overlap checklist. Each defect below is anchored in exact-candidate source.
- Runtime binaries were pre-verified against `/Users/devin/dsh-fleet51-runtime/build-manifest.json` before any launch attempt. Both `dsh` and `dsh-gpui` sha256 and size matched exactly, but their filesystem mtimes were earlier than the manifest mtimes (09:17:15Z/09:20:52Z vs 09:24:01Z); this is a freshness caveat. Runtime interaction was independently blocked by continuous ownership of `/tmp/dsh51-runtime-lock` by other lanes; this lane never acquired the lock, never launched a product process, and stopped its waiter before completion. No runtime pass/fail is claimed.

## Passing evidence

1. **Copy (non-settings-general surfaces):** direct comparisons are zero-diff across zh/en/ja/es/fr/de/ru/pt for chat settings 22 keys, theme 25, shortcuts 56, action-card settings 5, session log 4, permission settings 12, permission access popup 17, and Enter behavior 4. See `copy-diff-summary.json` and individual `*-diff.json` files.
2. **Appearance/font persistence helper:** appearance/theme/font writes use `persist_settings_ops`, which reads namespace revision and includes `expectedRevision` (`rust/apps/dsh-gpui/src/main.rs:7862-7874`); appearance application publishes local theme state (`main.rs:8091-8143`). This does **not** excuse direct transcript/Enter writers, which bypass it.
3. **Permission static structure:** settings/access permission copy is zero-diff, vector glyph structure exists, and the risk-confirmation overlay exists (`rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:593-799`). Structural presence is not modal-semantics parity; see D11.
4. **Runtime binary freshness:** manifest candidate is exact; `binary-verification.json` records sha256/size matches at `2026-11-29T09:33:27Z`. Manifest build time: `2026-11-29T09:24:01.185045+00:00`.

## Defect summary

Nineteen open defects are machine-readable in `defects.json`:

- D1-D3: transcript mode, collapse timing, and folded replies still do not affect production transcript filtering/grouping.
- D4-D6: content/code font behavior remains partial; user/inline-code surfaces still ignore key settings, and fallback lists collapse to the first family.
- D7: assistant Markdown links still receive no setting-controlled click handler.
- D8-D9: scoped settings do not publish oracle-optimistic shared values; direct transcript/Enter writes omit revision fencing.
- D10-D13: `/permission` popupSelect is absent; risk modal focus semantics, compact trigger mode, and error placement remain non-oracle.
- D14-D17: inherited fleet50 popover/input defects remain residual: cycle-only controls, missing keyboard/focus semantics, Enter outside-dismissal gap, and read-only font-family rows.
- D18-D19 are **new at 43a8b500**: five rust-only settings-group copy keys per locale (40 total diffs) and grouped/reordered Settings General rows that no longer match oracle slot order. Fleet45/fleet50 copy/order had passed.

## Fleet overlap classification

Fleet45 candidate: `94dca89161d346718661593dcac0d0b06be36273`. Fleet50 candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (used for D14-D17 overlap because those defects were first documented there).

- **Fixed:** none of the inherited defect areas is fully fixed.
- **Changed-but-residual:** D4 (assistant Markdown body now partly scales but user rows remain fixed), D5 (fenced production blocks now partly scale but inline code remains broken), D7, D9, D11.
- **Residual:** D1-D3, D6, D8, D10, D12-D17.
- **New at this exact candidate:** D18-D19.

## Runtime evidence / blocker

- Binary build time: `2026-11-29T09:24:01.185045+00:00`.
- Binary hash verification: `2026-11-29T09:33:27Z` (`runtime/actions.jsonl`, `runtime/binary-verification.json`). sha256/size match exactly; filesystem mtime differs from manifest mtime and is recorded as a freshness caveat.
- Lock wait: polls 1-4 at one-minute cadence, `09:33:27Z` through `09:36:27Z`. Other lanes continuously owned `/tmp/dsh51-runtime-lock` (observed owners included `right-sidebar-panels-residual` and `file-glob-grep-tools-residual`). The lane never acquired the lock.
- Launch time: none. Screenshot time: none. No screenshots exist because no process was launched.
- The waiting validator PID 64825 was killed before it could later acquire the lock. There is no abandoned candidate process or owned lock from this lane.

## Artifact index

- `result.json` — machine-readable lane report.
- `defects.json` — exact defects, reproduction, oracle/candidate refs, overlap classification.
- `pass-fail-matrix.json` — concise pass/fail/blocked matrix.
- `copy-diff-summary.json`, `*-diff.json` — direct mechanical copy comparison.
- `row-order.json` — exact grouped candidate row order and oracle expected order.
- `static/defect-probes.json`, `static/relevant-file-blob-equality.json`, `static/oracle-identity.json`, `logs/static-grep.txt` — mechanical probes.
- `excerpts/` — line-numbered exact candidate/oracle excerpts. Some file names retained from the reusable generator are range-based evidence; the defect JSON is authoritative for exact references.
- `runtime/` — binary verification, lock-wait actions, runtime blocker observation, driver script.
