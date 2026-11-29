# Static oracle comparison — exact candidate 4265dcaee0524760e053106a80a1dab890e3831f

Static Rust evidence was read with `git show 4265dcaee0524760e053106a80a1dab890e3831f:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout content was not used as source evidence. Focused exact excerpts are in `static-source-excerpts.txt`; mechanical extraction is in `admission-diff.json` and `static-source-identity.json`.

The runtime source checkout `/Users/devin/dsh-central-baea` was detached at exactly `4265dcaee0524760e053106a80a1dab890e3831f` when checked (`source-checkout-verification.txt`). This lane did not switch branches or edit source.

## TypeScript oracle contract relevant to Node/npm/payload

Oracle checkout `/Users/devin/repos/deepseek-harness` was at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` when read. Exact excerpts are in `oracle-excerpts.txt`.

- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125`: the Desktop application "must run without a system Node.js or pnpm installation"; the oracle runs dsh under bundled Electron/Node and every package operation uses bundled pnpm.
- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:126`: "Core installation at startup adds work even when offline"; `app.asar/dsh` carries a complete production dependency tree and the profile installs only external plugins.
- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:127`: CLI/Desktop do not share executable packages, activation, lockfiles, or `node_modules`.
- `/Users/devin/repos/deepseek-harness/apps/cli/README.md:46`: bundles resolve first from the dsh installation; only out-of-tree plugins resolve from profile `node_modules` installed by pnpm.
- `/Users/devin/repos/deepseek-harness/packages/boot/plugin-manager/src/official-install-target.ts:48-50`: an official source bundle is expected to have its built runtime already present; absence is a checkout preparation error, not runtime bootstrap work.

## Rust candidate mechanism at 4265dcae

- `rust/apps/dsh/src/runtime_boot.rs:163-197`: install-root discovery still falls back to the compile-time checkout when executable/cwd ancestors do not contain a packaged runtime.
- `rust/apps/cli/src/profile_resolution.rs:24-37`: boot collects admitted legacy names and invokes `materialize_legacy_payload` before activation.
- `rust/apps/cli/src/profile_resolution.rs:275-316`: `materialize_legacy_payload` writes `legacy-payload-materializer.mjs` and its config under `$DSH_HOME/legacy-plugin-payload`, then spawns `DSH_NODE_EXECUTABLE` or bare `node` with `Command::output()`.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:136-147`: if TypeScript is absent, the materializer runs `npm install --omit=dev --ignore-scripts --no-audit --no-fund typescript@<spec>` under `$DSH_HOME/legacy-plugin-payload/.build-tools`.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:261-285`: it scans the installation package dependency closure, not only rows live on the GPUI surface. `requestedEntries` is read at `:13` but is used only as cache-key input at `:325-331`; it does not bound the scan.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:383-389`: it runs another `npm install --omit=dev --ignore-scripts --no-audit --no-fund ...` for external dependencies in the temporary payload tree.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:417-496`: it transpiles scanned `.ts/.tsx` files with TypeScript and copies package source/assets into the generated payload.
- `rust/apps/cli/src/profile_resolution.rs:696-705` plus `rust/crates/cordis/src/js_bridge/node_worker.rs:187-212`: the compatibility worker launches `node` with `--import <legacy-runtime-resolution-loader.mjs> --input-type=module -e <embedded worker>`.
- Exact-candidate `git grep` for `max-old-space-size`, `max_semi_space`, `max-semi-space`, `heap-size`, and `heap_size` across `rust/apps/dsh`, `rust/apps/cli`, `rust/crates/cordis/src/js_bridge`, and `rust/apps/dsh-gpui` is empty: no V8 heap bound (`static-grep-verification.txt`).

## Mechanical oracle comparison

The candidate still materially diverges from the oracle distribution contract. In this validation runtime, first launch performs source scanning, TypeScript compilation, npm dependency resolution/installation, and payload copying into user state with system `node`/`npm`. The oracle explicitly makes core runtime preparation a build/package-time responsibility and requires Desktop to run without system Node/pnpm. This is a mechanical source/oracle mismatch, not a similarity judgment.

## fleet56 -> fleet57 memory-relevant source delta

Unlike the fleet55->fleet56 no-op, this lane-relevant surface changed slightly at candidate `4265dcae`, but not in a way that remediates the memory/payload mechanism (`static-source-identity.json`):

- `legacy-payload-materializer.mjs` is byte-identical to fleet56 (sha256 `cac06d236ba508e3c80ee8be41d8ee8cac2c1643f28eff877a41798619e1016d`).
- `profile_resolution.rs` is byte-identical to fleet56 (sha256 `fbcf7bc9e1a0f2c331a32cc3334e166ede430c16072482d649071b048659eedd`).
- `inventory.rs` changed only by removing `@deepseek-ai/dsh-client-remote-connection` from `EXPLICIT_LEGACY_ADMISSIONS`; mechanical extraction is 176 entries versus 177 at fleet56 (`admission-diff.json`). This is a one-row reduction, not scoping to live GPUI rows.
- `runtime_boot.rs` differs only in passing the native `sandboxPolicy` service into `install_agent_plane_bridge` (`runtime_boot.rs` diff around candidate line 603); install-root fallback behavior is unchanged.
- `node_worker.rs` changed by adding sandbox-policy snapshots/projections around candidate lines 983-1012, 5145-5169, and 6463-6467 plus tests. It did not add a Node heap bound, worker retirement policy, or payload lifecycle change. The pre-existing 32 MiB frame cap remains at `node_worker.rs:44-50` and the sanitizer remains at `node_worker.rs:5337-5395`.

Mechanical extraction at exact revisions gives 134 explicit legacy admissions at fleet45, 177 at fleet53-fleet56, and 176 at candidate `4265dcae`: +42 versus fleet45, one removed versus fleet45/fleet56 (`@deepseek-ai/dsh-client-remote-connection`) (`admission-diff.json`). The payload nevertheless scans the installation-wide dependency closure.

The desktop replacement plane remains absent: exact-candidate grep for `desktop_surface`, `register_desktop`, `DESKTOP_REPLACED`, `replaced_client`, and `replaced_api` in `rust/apps/dsh`/`rust/crates/boot/app-boot` is empty (`static-grep-verification.txt`).

Candidate memory remediation remains present but narrow: `node_worker.rs:44-50` caps one worker frame at 32 MiB, `node_worker.rs:276-301` treats overlong frames as transport faults, and `node_worker.rs:5337-5395` sanitizes non-plain/cross-referenced service objects with a 16,384-node budget. These changes address serialization explosions; they do not remove npm materialization, prepared-runtime divergence, the persistent compatibility worker, or the absent V8 heap bound.

## Payload-report transport remains regressed relative to fleet45

fleet45 used a small stdout envelope plus a durable report file (`fleet45-report-envelope-excerpt.txt`, regenerated here with `git show` at exact fleet45 revision `94dca89161d346718661593dcac0d0b06be36273`). Candidate behavior is unchanged from fleet56/fleet55/fleet54/fleet53 and still regressed mechanically:

- candidate `legacy-payload-materializer.mjs:347-350` writes the complete cached report JSON on stdout; `:496` writes the complete fresh report JSON on stdout;
- candidate `profile_resolution.rs:323-330` parses that stdout line directly as the report and never uses the durable report-path envelope.

This remains unnecessary full-report serialization/buffering through Node stdout and Rust `Command::output` plus the previously documented pipe fragility.
