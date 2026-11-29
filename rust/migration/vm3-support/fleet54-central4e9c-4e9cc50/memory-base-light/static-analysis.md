# Static analysis: fleet54 memory-base-light

Candidate inspected mechanically with `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:...` in `/Users/devin/dsh-central-baea`; the mutable parent checkout was not used as evidence. The exact-candidate memory gate remains a whole-process-tree external RSS contract:

- `rust/migration/validation/memory-rss-harness/src/lib.rs` lines 1-7 defines external `ps` process-tree RSS and the 150 MiB product budget.
- lines 17-18 define `DEFAULT_TOTAL_RSS_BUDGET_MIB: 150.0` and quiescent growth 16 MiB.
- `rust/migration/validation/README.md` lines 30-37 require base/light-use whole-app RSS below 150 MiB and cleanup.

Relevant boot/runtime implementation remains legacy-Node-based in exact candidate source:

- `rust/apps/cli/src/profile_resolution.rs` lines 24-41 collects admitted legacy entries and invokes `materialize_legacy_payload` during profile boot.
- lines 57-73 overlay the materialized payload, write a resolution loader, construct `NodeJsBridge`, and register `RuntimeLegacyResolver`.
- lines 275-316 write and execute `legacy-payload-materializer.mjs`; when `DSH_NODE_EXECUTABLE` is absent it uses bare PATH `node`.
- `rust/apps/cli/src/legacy-payload-materializer.mjs` lines 136-147 runs PATH/default `npm install` for TypeScript build tools.
- lines 383-389 run PATH/default `npm install` for external payload dependencies.

`git diff --quiet 6839679c8d6163bd9a392e397c242a1b385b661f 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057 -- rust/apps/cli/src/profile_resolution.rs rust/apps/cli/src/legacy-payload-materializer.mjs` reports no changes in those files. The post-fleet53 native agent-plane sharing commit `9059ff0d5` changes worker projections and host-service bridging, but it does not remove the Node bridge or payload materialization path above.

TypeScript oracle comparison: `rg` found no TypeScript/React fresh-boot whole-process-tree RSS benchmark, so the oracle comparison is contractual rather than numeric. `apps/desktop/README.md` line 110 requires independent bundled runtimes, line 125 requires operation without system Node.js/pnpm, line 126 says core carries a complete production dependency tree, and line 127 forbids sharing executable package state/node_modules across profile owners. The exact Rust candidate's fresh-profile source-checkout path instead materializes executable JavaScript payload state under the profile with PATH Node/npm. This supports MEM-BASE-2 residual unless runtime evidence contradicts it.

Runtime evidence remains authoritative; this file is not a memory verdict by itself.
