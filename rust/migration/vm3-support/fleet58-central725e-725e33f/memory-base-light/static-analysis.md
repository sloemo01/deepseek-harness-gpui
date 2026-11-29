# Static analysis: memory-base-light, exact candidate 725e33f2

Static inspection used `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:<path>` in `/Users/devin/dsh-central-baea`; it did not use the mutable parent checkout. Exact excerpts and line numbers are in `source-excerpts.txt`.

## Memory-relevant candidate implementation

- `rust/migration/validation/memory-rss-harness/src/lib.rs` lines 1-7 define the target as externally visible complete process-tree RSS and state that the 150 MiB product budget is whole-app RSS. Lines 17-18 set `DEFAULT_TOTAL_RSS_BUDGET_MIB = 150.0` and `DEFAULT_QUIESCENT_GROWTH_BUDGET_MIB = 16.0`.
- `rust/migration/validation/README.md` lines 30-37 state that the harness launches real `dsh-gpui` plus real `dsh` Host in an isolated desktop profile, samples the complete process tree with `ps`, enforces the 150 MiB base/light-use budget and bounded quiescent growth, then verifies cleanup. Release binaries are required.
- `rust/apps/cli/src/profile_resolution.rs` lines 24-41 collect admitted legacy entries and invoke `materialize_legacy_payload` during profile boot; lines 65-73 write the resolution loader, construct `NodeJsBridge`, and register `RuntimeLegacyResolver`.
- `rust/apps/cli/src/profile_resolution.rs` lines 275-316 write `legacy-payload-materializer.mjs` and its config under the isolated Harness home for a source checkout, then spawn `DSH_NODE_EXECUTABLE` or PATH `node` (lines 308-315).
- `rust/apps/cli/src/legacy-payload-materializer.mjs` lines 136-147 install TypeScript using `DSH_NPM_EXECUTABLE` or PATH `npm`; lines 383-389 install external dependencies using the same npm selection.

## Mechanical fleet57 comparison

`candidate-vs-fleet57-static-diff.txt` records sha256 for the four memory-relevant files at exact 725e33f2 and immediate fleet57 baseline 4265dcae. All four blobs are byte-identical:

- `rust/apps/cli/src/profile_resolution.rs`: `fbcf7bc9e1a0f2c331a32cc3334e166ede430c16072482d649071b048659eedd`
- `rust/apps/cli/src/legacy-payload-materializer.mjs`: `cac06d236ba508e3c80ee8be41d8ee8cac2c1643f28eff877a41798619e1016d`
- `rust/migration/validation/memory-rss-harness/src/lib.rs`: `f6d490d24cd77bedaf8675fae6f25903d6225a68c33d7dd6e33518c4522c92fb`
- `rust/migration/validation/README.md`: `dce873e2f5bbba764cf741bd1f07605fa8577094879050a43b90e13d8ee303ca`

This is mechanical static evidence only. Runtime pass/fail in this lane is derived from the fresh serialized measurement at exact candidate 725e33f2, not copied from fleet57.

## TypeScript oracle comparison

No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark was found (`oracle-search.txt`). The mechanical oracle comparison is therefore the packaging/runtime contract in `/Users/devin/repos/deepseek-harness/apps/desktop/README.md` lines 124-127 (`oracle-excerpts.txt`): Desktop/runtime release identity is unified; the application must run without a system Node.js or pnpm installation; `app.asar/dsh` carries a complete production dependency tree; and Desktop exclusively owns executable package-manager state. The exact candidate Rust compatibility path still spawns PATH `node`/`npm` in a fresh source-checkout profile when overrides are absent, so the runtime evidence for legacy materialization is directly relevant to that oracle contract.
