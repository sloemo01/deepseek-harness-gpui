# Static oracle comparison — exact candidate 973e20525b92dc7cd03d9f693c4dac30531dc9eb

Static Rust evidence was read with `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout content was not used as source evidence. Focused exact excerpts are in `static-source-excerpts.txt`; mechanical extraction is in `admission-diff.json` and `static-source-identity.json`.

The runtime source checkout `/Users/devin/dsh-central-baea` was detached at exactly `973e20525b92dc7cd03d9f693c4dac30531dc9eb` when checked (`source-checkout-verification.txt`), so a source-tree payload scan is the candidate tree rather than a post-candidate checkout.

## TypeScript oracle contract relevant to Node/npm/payload

Oracle checkout `/Users/devin/repos/deepseek-harness` was at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` when read. Exact excerpts are in `oracle-excerpts.txt`.

- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125`: the Desktop application "must run without a system Node.js or pnpm installation"; the oracle runs dsh under bundled Electron/Node and every package operation uses bundled pnpm.
- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:126`: "Core installation at startup adds work even when offline"; `app.asar/dsh` carries a complete production dependency tree and the profile installs only external plugins.
- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:127`: CLI/Desktop do not share executable packages, activation, lockfiles, or `node_modules`.
- `/Users/devin/repos/deepseek-harness/apps/cli/README.md:46`: bundles resolve first from the dsh installation; only out-of-tree plugins resolve from profile `node_modules` installed by pnpm.
- `/Users/devin/repos/deepseek-harness/packages/boot/plugin-manager/src/official-install-target.ts:48-50`: an official source bundle is expected to have its built runtime already present; absence is a checkout preparation error, not runtime bootstrap work.

## Rust candidate mechanism at 973e2052

- `rust/apps/dsh/src/runtime_boot.rs:163-197`: install-root discovery still falls back to the compile-time checkout when executable/cwd ancestors do not contain a packaged runtime. This exact `discover_install_directory` function is byte-identical to fleet54 even though the surrounding file changed.
- `rust/apps/cli/src/profile_resolution.rs:24-37`: boot collects admitted legacy names and invokes `materialize_legacy_payload` before activation.
- `rust/apps/cli/src/profile_resolution.rs:275-316`: `materialize_legacy_payload` writes `legacy-payload-materializer.mjs` and its config under `$DSH_HOME/legacy-plugin-payload`, then spawns `DSH_NODE_EXECUTABLE` or bare `node` with `Command::output()`.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:136-147`: if TypeScript is absent, the materializer runs `npm install --omit=dev --ignore-scripts --no-audit --no-fund typescript@<spec>` under `$DSH_HOME/legacy-plugin-payload/.build-tools`.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:261-285`: it scans the entire installation package dependency closure, not only rows live on the GPUI surface.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:383-389`: it runs another `npm install --omit=dev --ignore-scripts --no-audit --no-fund ...` for external dependencies in the temporary payload tree.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:417-496`: it transpiles scanned `.ts/.tsx` files with TypeScript and copies package source/assets into the generated payload.
- `rust/apps/cli/src/profile_resolution.rs:696-705` plus `rust/crates/cordis/src/js_bridge/node_worker.rs:187-212`: the compatibility worker launches `node` with `--import <legacy-runtime-resolution-loader.mjs> --input-type=module -e <embedded worker>`.
- Exact-candidate `git grep` for `max-old-space-size`, `max_semi_space`, `max-semi-space`, `heap-size`, and `heap_size` across `rust/apps/dsh`, `rust/apps/cli`, `rust/crates/cordis/src/js_bridge`, and `rust/apps/dsh-gpui` is empty: no V8 heap bound (`static-grep-verification.txt`).

## Mechanical oracle comparison

The candidate still materially diverges from the oracle distribution contract. In this validation runtime, first launch performs source scanning, TypeScript compilation, npm dependency resolution/installation, and payload copying into user state with system `node`/`npm`. The oracle explicitly makes core runtime preparation a build/package-time responsibility and requires Desktop to run without system Node/pnpm. This is a mechanical source/oracle mismatch, not a similarity judgment.

## fleet54 -> fleet55 memory-relevant source delta

The lane-relevant implementation is byte-identical to fleet54 for the payload path:

- `rust/apps/cli/src/legacy-payload-materializer.mjs`: sha256 `cac06d236ba508e3c80ee8be41d8ee8cac2c1643f28eff877a41798619e1016d`, 19,867 bytes at both `4e9cc501` and `973e2052`.
- `rust/apps/cli/src/profile_resolution.rs`: sha256 `fbcf7bc9e1a0f2c331a32cc3334e166ede430c16072482d649071b048659eedd`, 27,650 bytes at both revisions.
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs`: sha256 `96f6c45fae92694b43f64cd74bc70ecb9352858b5a61afc6d111e2e46d82e032`, 41,363 bytes at both revisions.
- `rust/crates/cordis/src/js_bridge/node_worker.rs`: sha256 `92f125b54b75566357baee400ad9d4b4de95f1c8e76025b5c826135cd81d8664`, 345,652 bytes at both revisions.

`rust/apps/dsh/src/runtime_boot.rs` differs at the whole-file level, but the lane-relevant `discover_install_directory` function is byte-identical to fleet54. Thus none of the post-fleet54 changes listed for this candidate changed the payload materializer, admission inventory, profile-resolution transport, compatibility-worker implementation, heap bound, or install-root fallback behavior.

Mechanical extraction at exact revisions gives 134 explicit legacy admissions at fleet45 and 177 at fleet53, fleet54, and candidate `973e2052`: +43 versus fleet45, all client-ui rows, none removed (`admission-diff.json`). The candidate equals fleet54 exactly. The payload nevertheless scans the installation-wide dependency closure.

The desktop replacement plane remains absent: exact-candidate grep for `desktop_surface`, `register_desktop`, `DESKTOP_REPLACED`, `replaced_client`, and `replaced_api` in `rust/apps/dsh`/`rust/crates/boot/app-boot` is empty (`static-grep-verification.txt`).

Candidate memory remediation remains present but narrow: `node_worker.rs:44-50` caps one worker frame at 32 MiB, `node_worker.rs:276-301` treats overlong frames as transport faults, and `node_worker.rs:5303-5360` sanitizes non-plain/cross-referenced service objects with a 16,384-node budget. These changes address serialization explosions; they do not remove npm materialization, prepared-runtime divergence, the persistent compatibility worker, or the absent V8 heap bound.

## Payload-report transport remains regressed relative to fleet45

fleet45 used a small stdout envelope plus a durable report file. Candidate behavior is unchanged from fleet54/fleet53 and still regressed mechanically:

- candidate `legacy-payload-materializer.mjs:347-350` prints the complete cached report JSON on stdout; `:496` prints the complete fresh report JSON on stdout;
- candidate `profile_resolution.rs:323-330` parses that stdout line directly as the report and never uses the durable report-path envelope.

This remains unnecessary full-report serialization/buffering through Node stdout and Rust `Command::output` plus the previously documented pipe fragility.
