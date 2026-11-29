# Static oracle comparison — exact candidate 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057

Static Rust evidence was read with `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout content was not used as source evidence. Focused exact excerpts are in `static-source-excerpts.txt`; mechanical extraction is in `admission-diff.json` and `static-source-identity.json`.

The runtime source checkout `/Users/devin/dsh-central-baea` was also verified at exactly `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` when the measurement ran, so the source-tree payload scan was the candidate tree rather than a post-candidate checkout.

## TypeScript oracle contract relevant to Node/npm/payload

Oracle checkout `/Users/devin/repos/deepseek-harness` was at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` when read.

- `apps/desktop/README.md:125`: the Desktop application "must run without a system Node.js or pnpm installation"; the oracle runs dsh under bundled Electron/Node and every package operation uses bundled pnpm.
- `apps/desktop/README.md:126`: "Core installation at startup adds work even when offline"; `app.asar/dsh` carries a complete production dependency tree and the profile installs only external plugins.
- `apps/desktop/README.md:127`: CLI/Desktop do not share executable packages, activation, lockfiles, or `node_modules`.
- `apps/cli/README.md:46`: bundles resolve first from the dsh installation; only out-of-tree plugins resolve from profile `node_modules` installed by pnpm.
- `packages/boot/plugin-manager/src/official-install-target.ts:48-50`: an official source bundle is expected to have its built runtime already present; absence is a checkout preparation error, not runtime bootstrap work.

## Rust candidate mechanism at 4e9cc501

- `rust/apps/dsh/src/runtime_boot.rs:162-197`: install-root discovery still falls back to the compile-time checkout when executable/cwd ancestors do not contain a packaged runtime. The measured Host argv confirms `/Users/devin/dsh-central-baea` (`process-summary.json`).
- `rust/apps/cli/src/profile_resolution.rs:24-37`: boot collects admitted legacy names and invokes `materialize_legacy_payload` before activation.
- `rust/apps/cli/src/profile_resolution.rs:275-316`: `materialize_legacy_payload` writes `legacy-payload-materializer.mjs` and its config under `$DSH_HOME/legacy-plugin-payload`, then spawns `DSH_NODE_EXECUTABLE` or bare `node` with `Command::output()`.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:136-147`: if TypeScript is absent, the materializer runs `npm install --omit=dev --ignore-scripts --no-audit --no-fund typescript@<spec>` under `$DSH_HOME/legacy-plugin-payload/.build-tools`.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:261-285`: it scans the entire installation package dependency closure, not only rows live on the GPUI surface.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:383-389`: it runs another `npm install --omit=dev --ignore-scripts --no-audit --no-fund ...` for external dependencies in the temporary payload tree.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:417-496`: it transpiles scanned `.ts/.tsx` files with TypeScript and copies package source/assets into the generated payload.
- `rust/apps/cli/src/profile_resolution.rs:696-705` plus `rust/crates/cordis/src/js_bridge/node_worker.rs:187-212`: the compatibility worker launches `node` with `--import <legacy-runtime-resolution-loader.mjs> --input-type=module -e <embedded worker>`.
- Exact-candidate `git grep` for `max-old-space-size`, `max_semi_space`, `max-semi-space`, `heap-size`, and `heap_size` across `rust/apps/dsh`, `rust/apps/cli`, `rust/crates/cordis/src/js_bridge`, and `rust/apps/dsh-gpui` is empty: no V8 heap bound.

## Mechanical oracle comparison

The candidate still materially diverges from the oracle distribution contract. In this validation runtime, first launch performs source scanning, TypeScript compilation, npm dependency resolution/installation, and payload copying into user state with system `node`/`npm`. The oracle explicitly makes core runtime preparation a build/package-time responsibility and requires Desktop to run without system Node/pnpm. This is a mechanical source/oracle mismatch, not a similarity judgment.

## fleet53 -> fleet54 memory-relevant source delta

The lane-relevant implementation is byte-identical to fleet53:

- `rust/apps/cli/src/legacy-payload-materializer.mjs`: md5 `da458ddd6083b7e9fae49d7934b34aa1`, 19,867 bytes at both `6839679c` and `4e9cc501`.
- `rust/apps/cli/src/profile_resolution.rs`: md5 `a8fe088cbf1fdd2adf876f829d9dd2a1`, 27,650 bytes at both revisions.
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs`: md5 `ec5c2f6a6b86ac4540c303006b6a94b8`, 41,363 bytes at both revisions.

Thus none of the post-fleet53 changes listed for this candidate changed the payload materializer, admission inventory, or profile-resolution transport. `rust/apps/dsh/src/runtime_boot.rs` and `node_worker.rs` did change for native agent-plane sharing/scoped reference handling, but the persistent worker topology and lack of heap bound remain.

Mechanical extraction at exact revisions gives 134 explicit legacy admissions at fleet45 and 177 at both fleet53 and candidate 4e9cc501: +43, all `@deepseek-ai/dsh-client-ui-*` rows, none removed (`admission-diff.json`). This corrects the absolute counts in the fleet53 artifact (138/181); the important +43 delta agrees and the measured composed entry count remains 172 versus fleet45's 129. The payload nevertheless scans the installation-wide dependency closure and produced the same 614-package report shape.

The desktop replacement plane remains absent: exact-candidate grep for `desktop_surface`, `register_desktop`, `DESKTOP_REPLACED`, `replaced_client`, and `replaced_api` in `rust/apps/dsh`/`rust/crates/boot/app-boot` is empty.

Candidate memory remediation remains present but narrow: `node_worker.rs:44-50` caps one worker frame at 32 MiB, `node_worker.rs:276-301` treats overlong frames as transport faults, and `node_worker.rs:5303-5360` sanitizes non-plain/cross-referenced service objects with a 16,384-node budget. These changes address serialization explosions; they do not remove npm materialization, prepared-runtime divergence, the persistent compatibility worker, or the absent V8 heap bound.

## Payload-report transport remains regressed relative to fleet45

fleet45 used a small stdout envelope plus a durable report file. Candidate behavior is unchanged from fleet53 and still regressed mechanically:

- candidate `legacy-payload-materializer.mjs:347-350` prints the complete cached report JSON on stdout; `:496` prints the complete fresh report JSON on stdout;
- candidate `profile_resolution.rs:323-330` parses that stdout line directly as the report and never uses the durable report-path envelope.

The measured first launch parsed successfully, so this is a source-proven robustness/memory regression rather than a boot failure in this run.
