# Static analysis: fleet55 memory-base-light

Candidate inspected mechanically with `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:...` in `/Users/devin/dsh-central-baea`; the mutable parent checkout was not used as evidence. `/Users/devin/dsh-central-baea` itself is a clean read-only validation checkout at exactly that commit (`git status --short` empty in static-command-transcript.txt). The exact-candidate memory gate remains a whole-process-tree external RSS contract:

- `rust/migration/validation/memory-rss-harness/src/lib.rs` lines 1-7 defines external `ps` process-tree RSS and the 150 MiB product budget.
- lines 17-18 define `DEFAULT_TOTAL_RSS_BUDGET_MIB: 150.0` and quiescent growth 16 MiB.
- `rust/migration/validation/README.md` lines 30-37 require base/light-use whole-app RSS below 150 MiB and cleanup.

Relevant boot/runtime implementation remains legacy-Node-based in exact candidate source:

- `rust/apps/cli/src/profile_resolution.rs` lines 24-41 collects admitted legacy entries and invokes `materialize_legacy_payload` during profile boot.
- lines 57-73 overlay the materialized payload, write a resolution loader, construct `NodeJsBridge`, and register `RuntimeLegacyResolver`.
- lines 275-316 write and execute `legacy-payload-materializer.mjs`; when `DSH_NODE_EXECUTABLE` is absent it uses bare PATH `node`.
- `rust/apps/cli/src/legacy-payload-materializer.mjs` lines 136-147 runs PATH/default `npm install` for TypeScript build tools.
- lines 383-389 run PATH/default `npm install` for external payload dependencies.

`git diff --quiet 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057 973e20525b92dc7cd03d9f693c4dac30531dc9eb -- rust/apps/cli/src/profile_resolution.rs rust/apps/cli/src/legacy-payload-materializer.mjs` returns rc=0: those memory-relevant implementation files are byte-identical to the immediate fleet54 baseline. The post-fleet54 permission presets, configured DeepSeek browser models, native-manager browser plugin controls, browser shortcut dialog, live-profile event-broker user questions, oracle Plugins bundle eligibility, browser landing/settings theme surfaces, live desktop model provider settings, and native reply bubbles do not alter those two files.

TypeScript oracle comparison: `rg` found no TypeScript/React fresh-boot whole-process-tree RSS benchmark, so the oracle comparison is contractual rather than numeric. `apps/desktop/README.md` line 110 requires independent bundled runtimes, line 125 requires operation without system Node.js/pnpm, line 126 says core carries a complete production dependency tree, and line 127 forbids sharing executable package state/node_modules across profile owners. The exact Rust candidate's fresh-profile source-checkout path instead materializes executable JavaScript payload state under the profile with PATH Node/npm. This supports MEM-BASE-2 residual unless runtime evidence contradicts it.

Runtime evidence remains authoritative; this file is not a memory verdict by itself.
