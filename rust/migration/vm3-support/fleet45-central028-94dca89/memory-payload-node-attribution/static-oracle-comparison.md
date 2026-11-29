# Static oracle comparison — exact candidate 94dca89161d346718661593dcac0d0b06be36273

Static Rust evidence below was read with `git show 94dca89161d346718661593dcac0d0b06be36273:<path>` from `/Users/devin/repos/deepseek-harness-gpui` or from the read-only exact build checkout `/Users/devin/dsh41-integrated-build` (`git rev-parse HEAD` = the same candidate). The mutable parent checkout was not used as source evidence.

## TypeScript oracle contract relevant to Node/npm/payload

Oracle checkout `/Users/devin/repos/deepseek-harness` was clean at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` when read.

- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125`: the Desktop application "must run without a system Node.js or pnpm installation"; the oracle bundles Electron/Node and bundled pnpm.
- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:126`: "Core installation at startup adds work even when offline" is rejected; `app.asar/dsh` carries a complete production dependency tree and the profile installs only external plugins.
- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:127`: CLI/Desktop do not share executable packages, activation, lockfiles, or `node_modules`.
- `/Users/devin/repos/deepseek-harness/apps/cli/README.md:46`: bundles resolve first from the dsh installation; only out-of-tree plugins resolve from profile `node_modules` installed by pnpm.
- `/Users/devin/repos/deepseek-harness/packages/boot/plugin-manager/src/official-install-target.ts:48-50`: an official source bundle is expected to have its built runtime already present; absence is a checkout preparation error, not a runtime bootstrap operation.

## Rust candidate mechanism

- `rust/apps/dsh/src/runtime_boot.rs:410-455`: `materialize_legacy_payload` writes `legacy-payload-materializer.mjs` into `$DSH_HOME/legacy-plugin-payload`, writes a config whose `sourceRoot` is the install checkout, then spawns `DSH_NODE_EXECUTABLE` or bare `node` and waits for materialization.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-147`: if TypeScript is absent, the materializer runs `npm install --omit=dev --ignore-scripts --no-audit --no-fund typescript@<spec>` under `$DSH_HOME/legacy-plugin-payload/.build-tools`.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:261-285`: it walks the entire installation package dependency closure, not merely the rows live on the desktop surface.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:386-392`: it runs a second `npm install --omit=dev --ignore-scripts --no-audit --no-fund ...` for every external dependency in one temp payload tree.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:420-449` (and following): it transpiles scanned `.ts/.tsx` files with TypeScript and copies package source/assets into the generated payload.
- `rust/apps/dsh/src/runtime_boot.rs:1018-1027` plus `rust/crates/cordis/src/js_bridge/node_worker.rs:278-283`: the compatibility bridge launches bare `node` (`--input-type=module -e <worker>`), with the generated ESM loader when needed. No `--max-old-space-size` or equivalent heap bound appears in the candidate (`git grep` for `max-old-space-size` in the relevant runtime paths has no hit).
- `rust/crates/host/src/desktop_runtime.rs:44-75` and `rust/apps/dsh/src/runtime_boot.rs:163-198`: the binary discovers a source/packaged install root through environment/ancestor lookup with a compile-time checkout fallback. In this fleet binary the materializer config confirms `/Users/devin/dsh41-integrated-build`, a read-only exact-candidate checkout.

## Mechanical oracle comparison

The candidate materially diverges from the oracle distribution contract: instead of shipping a complete prepared production dependency tree, first launch in this validation runtime performs source scanning, TypeScript compilation, npm dependency resolution/installation, and payload copying into user state using system `node`/`npm`. That is not a hand-waved similarity difference: the oracle explicitly treats core runtime preparation as a build/package-time responsibility and runtime without system Node/pnpm as a requirement. The Rust candidate's own comment at `runtime_boot.rs:410-413` says packaged installations already carry compiled packages, but the validated fleet binary still uses the source-checkout materialization path.

## Wave26/central26 memory-relevant changes since fleet40 b94d86436

- `rust/crates/boot/app-boot/src/units/u093a/desktop_plane.rs:17-42`: desktop-native API rows are registered as replaced rows because the GPUI Host owns the direct native command plane.
- `rust/crates/boot/app-boot/src/units/u093a/desktop_plane.rs:93-107`: `dsh-client-*` rows are registered as dead web-plane rows on GPUI desktop.
- `rust/apps/dsh/src/runtime_boot.rs:1065-1070`: these desktop replacements are registered only when `desktop_surface` is true.
- `rust/apps/dsh/src/desktop.rs:43-68`: desktop Host boots with `desktop_surface: true`.
- Mechanical diff of `rust/crates/boot/app-boot/src/units/u093a/inventory.rs` between fleet40 central `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` and this candidate reduces `LegacyAdmission` entries from 180 to 137; the removed rows are predominantly client UI rows.
- However `rust/apps/dsh/src/runtime_boot.rs:492-516` still collects payload entries by explicit legacy admission alone, and `runtime_boot.rs:1079-1088` materializes that collected list. API rows such as `@deepseek-ai/dsh-api-session-controller`, `@deepseek-ai/dsh-typert-registry`, `@deepseek-ai/dsh-host-open-in-app`, and `@deepseek-ai/dsh-cordis-client-runner` remain admissions even when desktop replacement means they do not activate through JS on this surface. Additionally the materializer's installation-wide dependency closure (`legacy-payload-materializer.mjs:261-285`) can defeat row-level filtering for disk/network cost.

## Node worker lifecycle changes since fleet40

- `rust/crates/cordis/src/js_bridge/node_worker.rs:66-83`: worker idle timeout defaults to 15 seconds when no live activation remains.
- `node_worker.rs:246-254`: `retire_metadata_worker` kills the stateless metadata worker.
- `node_worker.rs:256-275`: idle reaping kills a worker only when generation is unchanged and no activations remain.
- `node_worker.rs:556-575`: `eval`/`inspect` use a separate metadata slot; activations use the activation slot. The stated reason is that Node module imports are permanently cached by the importing process.
- `node_worker.rs:883-921`: activation IDs are reserved before activation RPC and removed on failure, preventing idle reaping during activation.
- `rust/apps/dsh/src/runtime_boot.rs:1237-1245`: immediately after composition, the Host retires the metadata worker and logs retained activation count.

These are real changes addressing the fleet40 observation that boot-time inspection/activation shared one replaced worker. They do not eliminate the structural Node compatibility worker, do not cap V8 heap, and do not remove npm from first-launch payload materialization.

## fleet45 delta verification at exact candidate 94dca8916

- `git diff 2675a9da...94dca8916 -- rust/apps/dsh rust/crates/cordis` is empty (0 lines): every file backing the analysis above — `runtime_boot.rs`, `legacy-payload-materializer.mjs`, `node_worker.rs`, `desktop_plane.rs`, `inventory.rs` — is byte-identical between the fleet44 and fleet45 candidates (md5 verified for the materializer and node_worker).
- `git grep -E 'max-old-space-size|max_semi_space' 94dca8916 -- rust/apps/dsh rust/crates/cordis/src/js_bridge rust/apps/dsh-gpui` still has zero hits: no V8 heap bound.
- The inter-candidate delta is confined to GPUI client UI (model picker in `rust/apps/dsh-gpui/src/main.rs`/`model_picker.rs`, workspace title projection in `rust/crates/client/ui-workspace`) plus the central 028c2cb8 visual parity merge — none of it touches payload materialization, npm usage, or the Node worker lifecycle. All fleet44 static findings therefore carry over unchanged; runtime numbers below confirm behaviorally.
