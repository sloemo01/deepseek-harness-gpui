# Static analysis at exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200

Method: all Rust candidate references were read with `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:path`, not the mutable parent checkout. Oracle references were read from `/Users/devin/repos/deepseek-harness` read-only; the checkout was not modified.

## Memory contract

Exact-candidate `rust/migration/validation/README.md` lines 30-37 state that `memory-rss-harness` launches real `dsh-gpui` + `dsh`, samples the complete process tree with `ps`, enforces the 150 MiB base/light-use whole-app RSS budget and bounded quiescent growth, and treats release binaries as the product contract. Exact-candidate `rust/migration/validation/memory-rss-harness/src/lib.rs` lines 1-7 repeat that the budget is whole-app process-tree RSS; lines 17-18 set `DEFAULT_TOTAL_RSS_BUDGET_MIB = 150.0` and `DEFAULT_QUIESCENT_GROWTH_BUDGET_MIB = 16.0`.

## Fresh-profile runtime composition risk

Exact-candidate `rust/apps/cli/src/profile_resolution.rs` lines 24-41 collect admitted legacy names and synchronously invoke `materialize_legacy_payload` during profile boot. Lines 65-73 write a resolution loader, construct `NodeJsBridge`, and register `RuntimeLegacyResolver`. Lines 308-316 choose `DSH_NODE_EXECUTABLE` or bare PATH `node` and spawn the materializer. Exact-candidate `rust/apps/cli/src/legacy-payload-materializer.mjs` lines 136-147 install TypeScript using `DSH_NPM_EXECUTABLE` or bare PATH `npm`; lines 383-389 install external dependencies through the same npm mechanism. This is direct exact-candidate source evidence that a fresh isolated profile can perform Node/npm compatibility-payload work at boot before product use.

## TypeScript oracle comparison

An exact grep over `/Users/devin/repos/deepseek-harness/apps`, `/docs`, and `/packages` for `150.?MiB|memory-rss|rss budget|whole-app RSS|process-tree RSS` produced zero rows (`oracle-search.txt`), so the TypeScript oracle has no fresh-boot whole-process-tree RSS benchmark to copy. Mechanical oracle comparison is therefore limited to packaging/runtime contracts: oracle `apps/desktop/README.md` lines 124-127 require a single release identity, no system Node/pnpm dependency, a complete production dependency tree in `app.asar/dsh`, and exclusive executable package-state ownership. Lines 40 and 50 describe the oracle's Electron/RunAsNode and bundled pnpm runtime model. These are architectural contracts, not a numeric RSS oracle.

## Fleet58 comparison input only

`candidate-vs-fleet58-static-diff.txt` records no changes in the profile-resolution, legacy-materializer, memory-harness, or validation-README blobs between fleet58 `725e33f29b3c3e336fa9aade145c7de68d95701b` and exact candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`. The JavaScript bridge blobs did change: `rust/crates/cordis/src/js_bridge/mod.rs` gained a `scopeKey` field and `node_worker.rs` gained native runtime-context transport/assembly logic (25 insertions, 1 deletion across the two files). That mechanical comparison does not itself prove runtime behavior; the runtime verdict comes only from the serialized fresh-boot measurement in this directory.
