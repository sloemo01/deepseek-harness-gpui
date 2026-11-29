# Static exact-candidate analysis: memory-base-light

Candidate: `31fa71b4669701467269b310d760e99e69779a77`  
Analysis time: 2026-11-29T06:36Z

## Exact source inspection

All Rust paths below were read with `git show 31fa71b4669701467269b310d760e99e69779a77:<path>` from `/Users/devin/repos/deepseek-harness-gpui`, not from the mutable parent checkout.

- `rust/migration/validation/memory-rss-harness/src/lib.rs:3-7` defines the product gate as external whole-process-tree RSS, not heap estimates, and states that the 150 MiB budget is whole-app RSS.
- `rust/migration/validation/memory-rss-harness/src/lib.rs:17-18` sets `DEFAULT_TOTAL_RSS_BUDGET_MIB = 150.0` and `DEFAULT_QUIESCENT_GROWTH_BUDGET_MIB = 16.0`.
- `rust/migration/validation/README.md:32-36` requires launching the real `dsh-gpui` shell and real `dsh` Host in an isolated desktop profile, sampling the complete process tree with `ps`, enforcing the 150 MiB base/light-use whole-app RSS budget and bounded quiescent growth, then verifying cleanup.
- `rust/apps/dsh/src/runtime_boot.rs:447-455` resolves legacy-payload materialization through `DSH_NODE_EXECUTABLE` or bare `node` on PATH and spawns that executable.
- `rust/apps/dsh/src/runtime_boot.rs:1018-1027` constructs a `NodeJsBridge` and optionally adds the generated resolution loader; `runtime_boot.rs:1087-1123` materializes the legacy payload before creating the Node compatibility bridge.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-145` invokes `npm install ... typescript@...` using `DSH_NPM_EXECUTABLE` or bare `npm` when TypeScript is absent.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:388-392` invokes `npm install` for external runtime dependencies using `DSH_NPM_EXECUTABLE` or bare `npm`.

## Mechanical fleet45-candidate comparison

`git diff --numstat 94dca89161d346718661593dcac0d0b06be36273 31fa71b4669701467269b310d760e99e69779a77 -- rust/apps/dsh/src/runtime_boot.rs rust/apps/dsh/src/assets/legacy-payload-materializer.mjs rust/migration/validation/memory-rss-harness/src/lib.rs rust/migration/validation/README.md` is empty. Thus the memory harness and the legacy payload/Node bridge mechanism are textually unchanged from the fleet45 candidate to the exact fleet46 candidate. This does not by itself prove runtime behavior is unchanged; the serialized runtime measurement is decisive.

## TypeScript/React oracle comparison

No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark was found by searching the oracle for `150 MiB`, `memory-rss`, `whole-app RSS`, and `process-tree RSS`; see `oracle-comparison.txt`. The applicable oracle evidence is contractual packaging/runtime behavior:

- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:110` says Desktop carries independent Python, Node.js, and pnpm distributions.
- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:116` says the private runtime `bin` directory is added only to package-installation processes, not the Host PATH.
- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125` says the application must run without a system Node.js or pnpm installation and uses bundled runtime/package-manager mechanisms.
- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:126` says `app.asar/dsh` carries a complete production dependency tree and the profile installs only external plugins.

The exact candidate Rust implementation instead spawns PATH `node`/`npm` for mandatory legacy payload materialization unless environment overrides are supplied. That is a mechanical divergence from the oracle runtime contract and is directly relevant to fleet45 MEM-BASE-2. It is not a hand-waved similarity judgment: the commands and fallback executable names are explicit in the exact candidate lines above.

## Runtime freshness

`/Users/devin/dsh-fleet46-runtime/build-manifest.json` has `candidate_commit` and `validation_head` equal to `31fa71b4669701467269b310d760e99e69779a77`, `built_at` `2026-11-29T06:28:47.371348+00:00`, and exact sha256 entries for `dsh` and `dsh-gpui`. Both binary hashes were verified before launch and are recorded in `exact-commands.txt` and `result.json`.
