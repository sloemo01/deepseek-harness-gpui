# Static oracle comparison — exact candidate 6839679c8d6163bd9a392e397c242a1b385b661f

Static Rust evidence was read with `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout content was not used as source evidence. Focused exact excerpts are in `static-source-excerpts.txt`; the mechanical admission-list diff is in `admission-diff.json`.

## TypeScript oracle contract relevant to Node/npm/payload

Oracle checkout `/Users/devin/repos/deepseek-harness` was at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` when read.

- `apps/desktop/README.md:125`: the Desktop application "must run without a system Node.js or pnpm installation"; the oracle runs dsh under bundled Electron/Node and every package operation uses bundled pnpm.
- `apps/desktop/README.md:126`: "Core installation at startup adds work even when offline"; `app.asar/dsh` carries a complete production dependency tree and the profile installs only external plugins.
- `apps/desktop/README.md:127`: CLI/Desktop do not share executable packages, activation, lockfiles, or `node_modules`.
- `apps/cli/README.md:46`: bundles resolve first from the dsh installation; only out-of-tree plugins resolve from profile `node_modules` installed by pnpm.
- `packages/boot/plugin-manager/src/official-install-target.ts:48-50`: an official source bundle is expected to have its built runtime already present; absence is a checkout preparation error, not runtime bootstrap work.

## Rust candidate mechanism at 6839679c

- `rust/apps/dsh/src/runtime_boot.rs:167-198`: install-root discovery still falls back to the compile-time checkout when the executable/cwd ancestors do not contain a packaged runtime. The measured Host argv confirms `/Users/devin/dsh-central-baea` (`process-summary.json`).
- `rust/apps/cli/src/profile_resolution.rs:24-37`: boot collects admitted legacy names and unconditionally invokes `materialize_legacy_payload` before activation.
- `rust/apps/cli/src/profile_resolution.rs:275-316`: `materialize_legacy_payload` writes `legacy-payload-materializer.mjs` and its config under `$DSH_HOME/legacy-plugin-payload`, then spawns `DSH_NODE_EXECUTABLE` or bare `node` with `Command::output()`.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:136-147`: if TypeScript is absent, the materializer runs `npm install --omit=dev --ignore-scripts --no-audit --no-fund typescript@<spec>` under `$DSH_HOME/legacy-plugin-payload/.build-tools`.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:261-285`: it scans the entire installation package dependency closure, not only rows live on the GPUI surface.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:383-389`: it runs another `npm install --omit=dev --ignore-scripts --no-audit --no-fund ...` for every external dependency in the temporary payload tree.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:417-496`: it transpiles scanned `.ts/.tsx` files with TypeScript and copies package source/assets into the generated payload.
- `rust/apps/cli/src/profile_resolution.rs:696-705` plus `rust/crates/cordis/src/js_bridge/node_worker.rs:187-212`: the compatibility worker launches bare `node` with `--import <legacy-runtime-resolution-loader.mjs> --input-type=module -e <embedded worker>`.
- Exact-candidate `git grep` for `max-old-space-size`, `max_semi_space`, `max-semi-space`, `heap-size`, and `heap_size` across `rust/apps/dsh`, `rust/apps/cli`, `rust/crates/cordis/src/js_bridge`, and `rust/apps/dsh-gpui` is empty: no V8 heap bound.

## Mechanical oracle comparison

The candidate still materially diverges from the oracle distribution contract. In this validation runtime, first launch performs source scanning, TypeScript compilation, npm dependency resolution/installation, and payload copying into user state with system `node`/`npm`. The oracle explicitly makes core runtime preparation a build/package-time responsibility and requires Desktop to run without system Node/pnpm. This is a mechanical source/oracle mismatch, not a similarity judgment.

## fleet45 -> fleet53 memory-relevant source delta

The fleet45 backing implementation in `rust/apps/dsh` has been split/moved rather than eliminated:

- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs` was deleted from the old location, but `rust/apps/cli/src/legacy-payload-materializer.mjs` exists at the candidate. The materializer is nearly the same program: old md5 `4d263d4618bad8369ae1544accfb0efc`, new md5 `da458ddd6083b7e9fae49d7934b34aa1`; the mechanical diff is only 3 insertions/6 deletions, mostly report-output shape.
- `materialize_legacy_payload` moved from fleet45 `rust/apps/dsh/src/runtime_boot.rs:410-489` to candidate `rust/apps/cli/src/profile_resolution.rs:275-359` with the same system-node/npm mechanism.
- fleet45 `rust/crates/boot/app-boot/src/units/u093a/desktop_plane.rs` is absent at the candidate. Exact-candidate grep for `desktop_surface`, `register_desktop`, `DESKTOP_REPLACED`, `replaced_client`, and `replaced_api` in `rust/apps/dsh`/`rust/crates/boot/app-boot` is empty. At fleet45, `desktop_plane.rs:17-42` replaced direct-native API rows and `desktop_plane.rs:93-107` treated GPUI `dsh-client-*` rows as dead web plane; `runtime_boot.rs:1067-1069` installed those replacements for desktop.
- Mechanical extraction of `EXPLICIT_LEGACY_ADMISSIONS` grew from 138 rows at fleet45 to 181 rows at candidate; 43 rows were added and none removed (`admission-diff.json`). Every added row is a `@deepseek-ai/dsh-client-ui-*` row, including `dsh-client-ui-action-cards` (`inventory.rs:107`), `dsh-client-ui-renderer` (`inventory.rs:223`), `dsh-client-ui-session` (`inventory.rs:235`), and `dsh-client-ui-workflow-run` (`inventory.rs:335`). The measured materializer requested 172 composed entries versus 129 at fleet45 even though the installation-wide dependency closure still produced the same 614-package report shape.
- fleet45 `node_worker.rs:66-83`, `246-275`, and `556-575` had a 15-second idle timeout, metadata-worker retirement, idle reaping, and separate metadata/activation slots. Candidate `node_worker.rs` has no `worker_idle_timeout`, metadata slot, idle reaper, or retirement hook; it keeps one lazy worker in `worker: Mutex<Option<WorkerProcess>>` (`node_worker.rs:104-117`) and only shuts it down at bridge shutdown (`node_worker.rs:1251-1262`). This is a deliberate lifecycle redesign, not an accidental restart loop, but it removes the prior stateless-metadata residency control.
- Candidate memory remediation is real but narrower than the lane defects: `node_worker.rs:44-50` caps a worker frame at 32 MiB, `node_worker.rs:249-301` treats overlong frames as transport faults, and `node_worker.rs:5150-5197` sanitizes non-plain/cross-referenced service objects with a 16,384-node budget. These changes address multi-GiB serialization explosions; they do not remove npm materialization, prepared-runtime divergence, the persistent compatibility worker, or the absence of a V8 heap bound.

## New report-transport regression visible in source

fleet45 `runtime_boot.rs:388-408` explicitly avoided depending on a long Node stdout line: the materializer emitted a small envelope and Rust read the complete report from disk because macOS pipe delivery had truncated a 64 KiB line in `Command::output`. Candidate behavior regresses mechanically:

- candidate `legacy-payload-materializer.mjs:347-350` prints the complete cached report JSON on stdout; `:496` prints the complete fresh report JSON on stdout;
- candidate `profile_resolution.rs:323-330` parses that stdout line directly as the report and never uses the durable report-path envelope.

The measured first launch happened to parse successfully, so this is not the cause of the measured RSS spike, but it is a new memory/robustness regression in the payload path relative to fleet45.
