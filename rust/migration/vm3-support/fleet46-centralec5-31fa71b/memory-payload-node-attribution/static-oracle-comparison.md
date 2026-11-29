# Static oracle comparison — exact candidate 31fa71b4669701467269b310d760e99e69779a77

Static Rust evidence was read with `git show 31fa71b4669701467269b310d760e99e69779a77:<path>` from `/Users/devin/repos/deepseek-harness-gpui`. The mutable parent checkout was not used as source evidence.

## TypeScript oracle contract relevant to Node/npm/payload

Oracle checkout `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (unchanged since fleet45; re-verified 2026-11-29T06:37Z).

- `apps/desktop/README.md` Runtime row (the table line after line 124): the Desktop application "must run without a system Node.js or pnpm installation"; the oracle runs under Electron with `ELECTRON_RUN_AS_NODE=1` and every package operation uses bundled pnpm.
- `apps/desktop/README.md` Package-sources row: "Core installation at startup adds work even when offline" is rejected; `app.asar/dsh` carries a complete production dependency tree and the profile installs only external plugins.
- `apps/desktop/README.md` State-ownership row: CLI/Desktop never share executable packages, activation, lockfiles, or `node_modules`.
- `packages/boot/plugin-manager/src/official-install-target.ts:48-50`: an official source bundle must carry its built runtime; absence is a checkout preparation error ("run pnpm install and pnpm run build"), not a runtime bootstrap operation.

## Rust candidate mechanism at exact candidate (line numbers verified by git show)

- `rust/apps/dsh/src/runtime_boot.rs:414-455`: `materialize_legacy_payload` writes `legacy-payload-materializer.mjs` into `$DSH_HOME/legacy-plugin-payload`, writes a config whose `sourceRoot` is the install checkout, then spawns `DSH_NODE_EXECUTABLE` or bare `node` (line 447) and waits for materialization. Comment at 410-413 admits packaged installations already carry compiled packages — the fleet binary still uses the source-checkout materialization path.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-147`: if TypeScript is absent, runs `npm install --omit=dev --ignore-scripts --no-audit --no-fund typescript@<spec>` under `$DSH_HOME/legacy-plugin-payload/.build-tools` using `DSH_NPM_EXECUTABLE` or bare `npm` (line 144).
- `legacy-payload-materializer.mjs:261-285`: walks the entire installation package dependency closure (`scanInstallationDependencyClosure`), not merely rows live on the desktop surface.
- `legacy-payload-materializer.mjs:388`: second `npm install` for every external dependency in one temp payload tree.
- `rust/apps/dsh/src/runtime_boot.rs:1018-1027` plus `rust/crates/cordis/src/js_bridge/node_worker.rs:278-283`: the compatibility bridge launches bare `node` (`--input-type=module -e <worker>`), with the generated ESM loader when needed.
- `node_worker.rs:66-83`: worker idle timeout (default 15s) reaps the worker when no activation remains — but no V8 heap bound: `git grep -E 'max-old-space-size|max_semi_space|max-semi-space' 31fa71b46 -- rust/apps/dsh rust/crates/cordis/src/js_bridge rust/apps/dsh-gpui` has ZERO hits.
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs`: 137 `LegacyAdmission` entries (unchanged since fleet45).

## fleet46 delta verification at exact candidate 31fa71b46

- `git diff 94dca8916 31fa71b46 -- rust/apps/dsh rust/crates/cordis` is EMPTY (0 lines). md5 per file, identical between the fleet45 and fleet46 candidates:
  - runtime_boot.rs 82fbc14e50f1a5d8dda0bbb5a427583f
  - legacy-payload-materializer.mjs 4d263d4618bad8369ae1544accfb0efc
  - node_worker.rs 14677997b4cdc8ffdc96065d4176de93
  - inventory.rs d4d6e9eef21449561d5cb4671f61a05a
  - desktop_plane.rs 8b8e187f23bcc22cd287ff606f07cdf9
- The full inter-candidate diff (53 files, +10358/-290) is confined to: GPUI/web client UI (ui-chat browser detail, ui-commands catalog, ui-open-in-app browser, ui-trajectory web, web shell/title plane), llm streaming/auth, session-title. NONE of it touches payload materialization, npm usage, Node worker lifecycle, inventory admissions, or desktop plane row replacement.
- Wave26 lanes and the central ec5e99a5 merge therefore do not affect this lane's defect surface. All fleet45 static findings carry over byte-identically; runtime numbers below confirm behaviorally.

## Build-checkout caveat

The fleet46 binary embeds a compile-time checkout fallback/ancestor lookup for its install root. The build checkout `/Users/devin/dsh41-integrated-build` currently resolves to `aa92bf5028de3426c46ee8e3627481b2dd7637b5`, a strict descendant of the candidate (`git merge-base --is-ancestor 31fa71b46 aa92bf50` = true) whose only delta vs the candidate is 17 rust client-UI files — zero payload/materializer/inventory/node inputs. The materializer scans the checkout's TypeScript `packages/` tree, which is byte-identical between the two commits for every input the materializer reads. Memory attribution therefore remains candidate-exact for this lane's defect surface.
