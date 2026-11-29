# Static oracle comparison — exact candidate 95f4830e7a686e3877023d3e25579d64674e42f2

Static Rust evidence below was read with `git show 95f4830e7a686e3877023d3e25579d64674e42f2:<path>` in `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout content was not used as source evidence. The runtime payload source root used by the binary is `/Users/devin/dsh41-integrated-build`, whose `git rev-parse HEAD` is exactly `95f4830e7a686e3877023d3e25579d64674e42f2` (clean status output empty). Oracle checkout `/Users/devin/repos/deepseek-harness` is `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` with no relevant local modifications.

## TypeScript oracle contract relevant to Node/npm/payload

- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125`: the Desktop application “must run without a system Node.js or pnpm installation”; it runs dsh under Electron as Node and uses bundled pnpm for package operations.
- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:126`: core installation at startup is rejected; `app.asar/dsh` carries a complete production dependency tree and profiles install only external plugins.
- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:127`: CLI/Desktop do not share executable packages, activation, lockfiles, or `node_modules`.
- `/Users/devin/repos/deepseek-harness/apps/cli/README.md:46`: bundles resolve first from the dsh installation; only out-of-tree plugins resolve from profile `node_modules` installed by pnpm.
- `/Users/devin/repos/deepseek-harness/packages/boot/plugin-manager/src/official-install-target.ts:22` and `:48-50`: a source installation missing a built runtime is a checkout preparation error (`run pnpm install and pnpm run build`), not a runtime bootstrap operation.

## Exact Rust candidate mechanism

- `rust/apps/dsh/src/runtime_boot.rs:410-455`: `materialize_legacy_payload` writes `legacy-payload-materializer.mjs` under `$DSH_HOME/legacy-plugin-payload`, writes config with `sourceRoot` equal to the install checkout, then spawns `DSH_NODE_EXECUTABLE` or bare `node` and waits.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-147`: if TypeScript is absent, the materializer runs `npm install --omit=dev --ignore-scripts --no-audit --no-fund typescript@<spec>` in `$DSH_HOME/legacy-plugin-payload/.build-tools`.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:261-285`: it scans the entire installation package dependency closure rather than only rows live on the GPUI desktop surface.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:386-392`: it runs a second `npm install --omit=dev --ignore-scripts --no-audit --no-fund ...` for all external dependencies in one temporary payload tree.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:420-449`: it transpiles scanned `.ts/.tsx` files with TypeScript and writes duplicated `lib`/`lib/types` outputs.
- `rust/apps/dsh/src/runtime_boot.rs:1079-1088`: boot collects admitted legacy names and unconditionally invokes the materializer before runtime resolution.
- `rust/apps/dsh/src/runtime_boot.rs:1018-1027`: the compatibility bridge defaults `node_bin` to bare `node`; `--experimental-loader` is the only automatic argument. Exact-candidate `git grep -E 'max-old-space-size|max_semi_space|max-semi-space' ...` over `rust/apps/dsh`, `rust/crates/cordis/src/js_bridge`, and `rust/apps/dsh-gpui` has zero hits (see `static-diff-and-hashes.txt`).
- `rust/crates/cordis/src/js_bridge/node_worker.rs:278-299`: the worker spawn is `node [node_args] --input-type=module -e <worker_script>`, stdin/stdout piped, stderr inherited. No V8 heap bound is passed.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:563-581`: `eval`/`inspect` use a separate metadata worker slot; activations use the activation slot. `runtime_boot.rs:1237-1245` retires the metadata worker immediately after composition and reports retained activations.

## Mechanical fleet45-to-candidate comparison

- `legacy-payload-materializer.mjs` is byte-identical between fleet45 `94dca89161d346718661593dcac0d0b06be36273` and candidate `95f4830e7a686e3877023d3e25579d64674e42f2` (md5 `4d263d4618bad8369ae1544accfb0efc` both ways).
- `runtime_boot.rs` changed only activation metadata shape (`base_url`) and tests; the materialization, collection, spawn, and retirement line mechanisms above are unchanged.
- `desktop_plane.rs` is byte-identical; `inventory.rs` still reports 137 `LegacyAdmission` occurrences in both candidates. The inventory diff is test-only `base_url` field adaptation, not an admission reduction.
- `node_worker.rs` changed materially (+1427/-69 lines) and `electron_shim.cjs` is new (+1212 lines). The central merge adds bounded JSON sanitization (`node_worker.rs:4439-4475`), a 32 MiB worker-frame transport bound (`node_worker.rs:46-52`, reader use around `:335-383`), bounded queues, activation-scoped disposal, and a worker-private Electron compatibility shim (`node_worker.rs:1698-1722`). These changes target bridge correctness and runaway serialization memory; they do not remove the resident Node compatibility process, do not use a bundled Node/Electron executable, and do not cap V8 heap.
- The new base-url plumbing (`runtime_boot.rs:323-345`, `node_worker.rs:859-920`) improves module resolution fidelity. It does not change the first-launch payload build path or npm invocation.

## Mechanical oracle comparison verdict

The candidate still materially diverges from the oracle distribution contract: rather than shipping a complete prepared production dependency tree, first launch in this validation runtime performs source scanning, TypeScript compilation, npm dependency resolution/installation, and payload copying into user state using system `node`/`npm`. This is mechanical, not similarity-based: the oracle explicitly requires operation without system Node/pnpm and treats built runtime absence as a package-time error. Central 5fb's worker memory hardening is real but orthogonal to the fleet45 payload disk/RSS defect and does not by itself eliminate steady-state Node residency.
