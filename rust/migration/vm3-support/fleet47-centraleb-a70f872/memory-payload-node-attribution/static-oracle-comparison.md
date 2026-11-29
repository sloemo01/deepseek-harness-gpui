# Static oracle comparison — exact candidate a70f8725f89a66a9ba425bb05e98adaf4003fe28

Static Rust evidence was read with `git show a70f8725f89a66a9ba425bb05e98adaf4003fe28:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout was not used as source evidence. TypeScript oracle checkout `/Users/devin/repos/deepseek-harness` was clean at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` when read.

## TypeScript oracle contract relevant to Node/npm/payload

- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125`: the Desktop application "must run without a system Node.js or pnpm installation"; the oracle runs dsh under Electron as Node and uses bundled pnpm.
- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:126`: "Core installation at startup adds work even when offline" is rejected; `app.asar/dsh` carries a complete production dependency tree and the profile installs only external plugins.
- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:127`: CLI/Desktop do not share executable packages, activation, lockfiles, or `node_modules`.
- `/Users/devin/repos/deepseek-harness/apps/cli/README.md:46`: bundles resolve first from the dsh installation; only out-of-tree plugins resolve from profile `node_modules` installed by pnpm.
- `/Users/devin/repos/deepseek-harness/packages/boot/plugin-manager/src/official-install-target.ts:48-50`: an official source bundle is expected to have its built runtime already present; absence is a checkout preparation error, not a runtime bootstrap operation.

## Rust candidate mechanism at exact a70f8725

- `rust/apps/dsh/src/runtime_boot.rs:410-455`: `materialize_legacy_payload` writes `legacy-payload-materializer.mjs` into `$DSH_HOME/legacy-plugin-payload`, writes a config whose `sourceRoot` is the install checkout, then spawns `DSH_NODE_EXECUTABLE` or bare `node` and waits for materialization.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-147`: if TypeScript is absent, the materializer runs `npm install --omit=dev --ignore-scripts --no-audit --no-fund typescript@<spec>` under `$DSH_HOME/legacy-plugin-payload/.build-tools`.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:261-285`: it walks the entire installation package dependency closure, not merely rows live on the GPUI desktop surface.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:386-392`: it runs a second `npm install --omit=dev --ignore-scripts --no-audit --no-fund ...` for every external dependency in one temporary payload tree.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:420-449`: it transpiles scanned `.ts/.tsx` files with TypeScript and writes compiled JavaScript into the generated payload.
- `rust/apps/dsh/src/runtime_boot.rs:492-516`: payload names are collected by explicit legacy admission alone.
- `rust/apps/dsh/src/runtime_boot.rs:1079-1088`: the composed desktop profile still materializes that collected legacy list during profile boot.
- `rust/apps/dsh/src/runtime_boot.rs:1018-1027` plus `rust/crates/cordis/src/js_bridge/node_worker.rs:278-290`: the compatibility bridge launches `node` (`--input-type=module -e <worker>`), with the generated ESM loader when needed. `NodeJsBridgeConfig::default` uses bare `node` at `node_worker.rs:76-83`.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:66-83`: worker idle timeout defaults to 15 seconds only when no live activation remains.
- `node_worker.rs:246-254`: `retire_metadata_worker` kills only the stateless metadata worker.
- `node_worker.rs:256-275`: idle reaping kills a worker only when generation is unchanged and no activations remain.
- `node_worker.rs:556-575`: `eval`/`inspect` use a separate metadata slot; activations use the activation slot because Node module imports are permanently cached by the importing process.
- `node_worker.rs:890-921`: activation IDs are reserved before activation RPC and removed on failure, preventing idle reaping during activation.
- `rust/apps/dsh/src/runtime_boot.rs:1237-1245`: immediately after composition, the Host retires the metadata worker and logs retained activation count.
- No `--max-old-space-size`, `--max-semi-space-size`, or equivalent V8 heap bound appears in the exact candidate runtime paths (`git grep` command in `exact-commands.txt` produced no hits).
- `rust/crates/host/src/desktop_runtime.rs:44-75` and `rust/apps/dsh/src/runtime_boot.rs:163-198`: the binary discovers a source/packaged install root through environment/ancestor lookup with a compile-time checkout fallback.

## Mechanical oracle comparison

The candidate materially diverges from the oracle distribution contract: instead of shipping a complete prepared production dependency tree, first launch in this validation runtime performs source scanning, TypeScript compilation, npm dependency resolution/installation, and payload copying into user state using system `node`/`npm`. The oracle explicitly treats core runtime preparation as a build/package-time responsibility and requires runtime without system Node/pnpm. The Rust candidate's own comment at `runtime_boot.rs:410-413` says packaged installations already carry compiled packages, but the validated fleet binary still uses the source-checkout materialization path.

## fleet45 -> a70f8725 exact-source delta relevant to this lane

Compared with fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273`:

- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs` is byte-identical (SHA256 `aeae031ee37787a840a80cd7827c039ae73fa24fc3e04baca6162b197cdad5f7` in both).
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs` is byte-identical (SHA256 `e4cb3983bb7cb50edbb07e718273a7e29f0680bd42e1707c928d2206f0f3671e`); `EXPLICIT_LEGACY_ADMISSIONS` still contains 137 `LegacyAdmission` entries.
- `rust/crates/boot/app-boot/src/units/u093a/desktop_plane.rs` is byte-identical (SHA256 `238798e4359f3c2d1b200f8e4c37c3c46520beba1b51a28031fcb1042ef25b0d`).
- `rust/apps/dsh/src/runtime_boot.rs` changed only one test-call argument inside `mod tests`; production materialization/bridge code is unchanged.
- `rust/crates/cordis/src/js_bridge/node_worker.rs` did change: file bytes 231,657 -> 241,501 and embedded worker script bytes 162,277 -> 170,708 (+8,431 bytes, +184 lines). The diff adds command registration capture/mirroring and a real one-chunk `Readable` request stream; it does **not** alter worker spawn executable, idle retirement conditions, activation retention, or add a heap bound.
- `rust/crates/cordis/src/js_bridge/mod.rs` grew 74,507 -> 84,519 bytes, adding `JsCommandMirror`, `JsCommandCapture`, `JsCommandInvocationFacts`, and `invoke_command` boundary surface.
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs` now mounts a native commands plugin and publishes `cordis.jsCommandMirror`; `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs` adds a Loader-backed inventory facade. Neither touches payload materialization.
- The remaining relevant diff is GPUI client/workspace-file UI and desktop remote wiring; none of it changes npm, payload, or worker lifecycle.
- The materializer's package-input diff (`packages`, `vendor`, `apps/cli`, root `package.json`, `pnpm-lock.yaml`) contains only the added `packages/packages` symlink. The scanner uses `Dirent.isDirectory()` at `legacy-payload-materializer.mjs:48-50`; a symlink dirent is not scanned as a package group, so this does not alter the scanned dependency closure.

`rust/crates/boot/app-boot/src/units/u093a/desktop_plane.rs:17-42` still marks API rows replaced on GPUI desktop, and `:93-107` marks `dsh-client-*` rows dead web-plane rows. Nevertheless `runtime_boot.rs:492-516` collects payload entries by explicit legacy admission alone, and `runtime_boot.rs:1079-1088` materializes them. API rows such as `@deepseek-ai/dsh-api-session-controller` (`inventory.rs:46-49`), `@deepseek-ai/dsh-cordis-client-runner` (`inventory.rs:202-205`), and `@deepseek-ai/dsh-host-open-in-app` (`inventory.rs:270-273`) remain explicit admissions even when desktop replacement means they do not activate through JS on this surface. Additionally the materializer's installation-wide dependency closure (`legacy-payload-materializer.mjs:261-285`) can defeat row-level filtering for disk/network cost.

## Static conclusion for fleet45 overlap

The fleet45 payload/materialization defect is statically residual and effectively unchanged at a70f8725. The Node-worker steady-memory defect is also structurally residual: there is still a permanent activation worker whose memory is module-cache dominated and uncapped. The candidate's command-mirror additions may change its exact steady RSS, but they do not fix the defect. Runtime measurement in this artifact directory determines whether the exact numbers are unchanged, regressed, or improved.
