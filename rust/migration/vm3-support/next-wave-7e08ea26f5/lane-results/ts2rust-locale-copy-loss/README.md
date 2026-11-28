# TS2RUST locale/copy conversion-loss lane

Confirmed locale extraction was using compiler projection output rather than executing exact current TypeScript source dictionaries. Fix commit `239fd84b204a4f2af242aa142cc3d643c8a2c355` updates extraction to execute oracle `.ts`/`.tsx` locale sources through the oracle checkout's `tsx` loader, validates per-language key sets against English, and validates interpolation placeholder sets. `gen_assets.py` now writes the same generated locale catalog to ui-prelude and ui-core to prevent manual-copy drift.

Validation: `node --check` passed; source extraction against `/Users/devin/repos/deepseek-harness` produced 25224 rows across 66 namespaces with SHA-256 `6175fd09d5b069de3c5e10115e85b8aaeca6e6e15fd830bb484a2089d2b01d8e`. Full row output is reproducible with `node rust/crates/ui-prelude/tools/extract-locales.mjs --root /Users/devin/repos/deepseek-harness`.
