# TS2RUST locale/copy conversion-loss audit

Base: `7e08ea26f59d760bd27f63eba118d3a09d0a669a`  
Lane branch: `vm3rem2/ts2rust-locale-copy-loss`  
Lane commit: `239fd84b204a4f2af242aa142cc3d643c8a2c355`  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Central Rust reference: `/Users/devin/dsh-main-7e08` at `7e08ea26f5` (read-only for this lane)

## Executive result

The active generated locale asset tables are already an exact projection of the current TypeScript oracle: **25,224/25,224 rows, 66/66 namespaces, 3,153 distinct namespace/key pairs per language, 8 languages, zero missing/extra/changed/duplicate rows**. The rows include **501 interpolation-bearing keys**, **22 explicit `.one`/`.other` plural pairs**, `common.number.thousand`, `common.number.million`, `chat.number.groupSeparator`, and schedule `time.locale` keys. Key sets and placeholder multisets are balanced across all 8 languages.

Nevertheless, the conversion pipeline itself had two confirmed isolated defects, both fixed locally in this lane:

1. `extract-locales.mjs` could not run at all against the clean source oracle because it required compiled `lib/types/*.js` files. Baseline extraction coverage was therefore **0/66 namespaces** on this machine.
2. `gen_assets.py` wrote only the ui-prelude copy of the generated table, while the active platform-neutral catalog lives in ui-core. The current files happen to be exact, but regeneration did not mechanically update the active catalog.

Broader conversion-loss defects remain confirmed but intentionally not fixed in this lane because they are product/runtime implementation concerns or generic skeleton redesign work outside the isolated asset-extraction fix.

## Oracle semantics established

`/Users/devin/repos/deepseek-harness/packages/client/locale/src/client/index.ts`:

- Lines 470-478: missing lookup order is active-language fallback chain in the requested namespace, then the same chain in `common`, then raw key. Interpolation is a single regex substitution pass over the template. Substituted parameter values are not rescanned, and unknown placeholders remain verbatim.
- Lines 318-326: initial catalog resolution consumes bootstrap/browser language preferences via `resolveInitialLocale(locales, this.bootstrap?.languages)`.
- Lines 260-262: durable preference writes canonical `match.id`, not the caller spelling.

`/Users/devin/repos/deepseek-harness/packages/client/locale/src/locale-settings.ts` currently declares `LOCALE_IDS = ['zh', 'en']`; the runtime catalog is registration-driven and the generated Rust assets include the full current 8-language dictionaries.

## Confirmed conversion-loss defects

### Fixed in this lane

1. **Locale extractor required absent compiler artifacts**
   - Before fix, `node rust/crates/ui-prelude/tools/extract-locales.mjs --root /Users/devin/repos/deepseek-harness` failed with `ERR_MODULE_NOT_FOUND` for `packages/client/locale/lib/types/locales/index.js` (`baseline-extractor-failure.txt`).
   - Cause: the extractor imported only compiled `lib/types` JavaScript, while a clean oracle checkout has source plus installed dependencies but no compiler projection.
   - Fix in `/Users/devin/dsh2-lane-ts2rust-locale-copy-loss/rust/crates/ui-prelude/tools/extract-locales.mjs` lines 127-181: map compiled paths back to their `.ts`/`.tsx` source counterpart, install the oracle checkout's `tsx` ESM loader with the oracle `tsconfig.base.json`, and execute current TypeScript sources. Compiled output remains only a fallback for older checkouts.
   - This is essential for exact conversion because spread-derived dictionaries must be evaluated at runtime; static object-literal scanning alone cannot know the final keys/values.

2. **Asset generator did not write the active ui-core catalog**
   - `/Users/devin/dsh2-lane-ts2rust-locale-copy-loss/rust/crates/ui-prelude/tools/gen_assets.py` lines 232-243 now renders the table once and writes both:
     - `rust/crates/ui-prelude/src/generated/locales.rs`
     - `rust/crates/client/ui-core/src/locale/generated.rs`
   - This prevents future manual-copy drift. No generated files needed changing in this commit because both existing copies already matched the oracle exactly.

3. **Missing-key/placeholder validation was absent**
   - `extract-locales.mjs` lines 210-240 now fail loudly when any language dictionary is missing, its key set differs from English, a message is not a string, or a translation's placeholder multiset differs from English. Current oracle validation passes.

### Confirmed, intentionally not fixed in this isolated lane

4. **Central Rust runtime interpolation is not oracle-equivalent**
   - Rust `/Users/devin/dsh-main-7e08/rust/crates/client/ui-core/src/locale/runtime.rs` lines 510-523 loops over parameters and calls `template.replace(&format!("{{{name}}}"), value)`.
   - This is sequential rescanning: an earlier substituted value containing `{later}` can be rewritten by a later parameter, unlike oracle lines 475-477, which scan the original template exactly once.
   - `MessageCatalog::text_with` in `/Users/devin/dsh-main-7e08/rust/crates/client/ui-core/src/locale/mod.rs` has the correct single-pass scanner, and some local units (for example `ui-workspace/src/units/u163a/locales.rs`) copy that behavior, but central `LocaleRuntime::translate` does not.
   - Static search found 33 `replace(&format!` occurrences in client crates and 18 in experimental crates. Not every hit was individually triaged as a user-visible locale path, but the central runtime hit is definitive.
   - Example semantic divergence: template `{a} {missing}` with `a="{missing}"` should stay `{missing} {missing}` under oracle single-pass behavior; sequential replacement can rewrite the substituted first occurrence if `missing` is later supplied.

5. **Rust catalog publication drops bootstrap/system language hints**
   - Oracle line 318 passes `this.bootstrap?.languages` into `resolveInitialLocale`.
   - Rust `runtime.rs` line 630 calls `resolve_initial_locale(&locales, None)`, so browser/system ordered language hints are discarded whenever the catalog is published.

6. **Rust durable preference write is not canonicalized**
   - Oracle lines 260-262 write `match.id`.
   - Rust `runtime.rs` lines 346-363 resolve `found.id` correctly in memory but line 362 writes original `id` to host storage. Mixed-case or alias input can persist a noncanonical spelling.

7. **Generic ts2rust skeleton erases locale object/type information**
   - Probe of the recommendation locale module rendered only `pub type RecommendationKey = serde_json::Value;` and emitted no dictionary entries/functions.
   - The extractor IR records raw object literals, but the skeleton only emits callable/object members it understands and does not preserve runtime-evaluated dictionaries or exact key unions. This is a real skeleton migration-aid gap.
   - The authoritative asset path is now the fixed extractor plus generated catalog; skeleton behavior still needs a dedicated generic-data conversion design rather than a hand approximation. This lane did not invent one.

## Positive parity evidence

- Fixed extractor output: `oracle-locale-payload.json`.
- Comparison: `generated-comparison.json` reports both generated catalogs exactly equal to oracle extraction:
  - rows: 25,224/25,224
  - namespaces: 66/66
  - missing rows: 0
  - extra rows: 0
  - changed rows: 0
  - duplicate rows: 0
- The ui-prelude and ui-core generated files are semantically identical row-for-row, despite rustfmt formatting differences from raw generator output.
- `/Users/devin/dsh-main-7e08/rust/crates/ui-prelude/src/locale.rs` preserves explicit plural semantics: count `1` selects `.one`, all other counts select `.other`; the oracle does not use CLDR plural categories.
- Representative direct central catalog lookups (`conversation.placeholder.hero`, `conversation.placeholder.default`, `sidebar.session.new`, `sidebar.session.new.label`, `sidebar.navigation.label`) all exist in the oracle/generated catalog.
- Sampled manually split unit locale tables also matched oracle entries exactly in the parsed static audit (`rust-locale-files-audit.json`: 17 files, 9,192 exact key/language entries, 0 changed entries). That scan is a conservative parser over simple tables, not a full Rust compiler analysis.

## Commands run (cargo-independent)

```sh
node --check rust/crates/ui-prelude/tools/extract-locales.mjs
python3 -m py_compile rust/crates/ui-prelude/tools/gen_assets.py
git diff --check
node rust/crates/ui-prelude/tools/extract-locales.mjs --root /Users/devin/repos/deepseek-harness \
  >/tmp/fixed-oracle-locale-payload2.json
python3 /tmp/compare-locales.py \
  /tmp/fixed-oracle-locale-payload2.json \
  /Users/devin/dsh-main-7e08/rust/crates/client/ui-core/src/locale/generated.rs \
  /Users/devin/dsh-main-7e08/rust/crates/ui-prelude/src/generated/locales.rs \
  > generated-comparison.json
python3 rust/crates/ui-prelude/tools/gen_assets.py
```

`gen_assets.py` completed (`tokens 325 icons 71 messages 25224`, see `gen-assets-out.txt`) and the generated locale copies were semantically exact. Generated files were then restored because raw generator output is unformatted relative to committed rustfmt output and this lane only needed pipeline ownership validation, not a formatting-only regeneration diff.

No cargo build/test was run and no `CARGO_TARGET_DIR` was created.

## Artifact index

- `audit-report.md` — this report
- `generated-comparison.json` — exact generated-table comparison
- `oracle-locale-payload.json` — fixed extractor output, 25,224 rows
- `baseline-extractor-failure.txt` — original clean-oracle extraction failure
- `compare-locales.py`, `probe-extract-locales.mjs`, `audit-rust-locale-files.py` — cargo-independent probe scripts
- `rust-locale-files-audit.json` — conservative static scan of local Rust unit locale tables
- `gen-assets-out.txt`, `theme-parity-out.txt` — validation output
