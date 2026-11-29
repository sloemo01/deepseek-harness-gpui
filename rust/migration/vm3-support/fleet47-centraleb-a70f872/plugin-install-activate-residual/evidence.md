# fleet47 plugin-install-activate-residual evidence

Lane: `plugin-install-activate-residual`  
Exact candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`  
Fleet45 baseline: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/plugin-install-activate-residual/`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (same oracle commit used by fleet45)

## Freshness and exact-source method

`build-manifest.json` was present at validation start and names candidate commit `a70f8725f89a66a9ba425bb05e98adaf4003fe28`, built at `2026-11-29T06:54:46.166035+00:00`.

Binary verification at `2026-11-29T06:55:39Z` and again by `runtime_probe.py`:

- `/Users/devin/dsh-fleet47-runtime/dsh`: sha256 `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0`, size `61322360` in the manifest comparison performed by the probe; the direct stat recorded size `61322320` (see `binary-verification.json` for the authoritative probe comparison)
- `/Users/devin/dsh-fleet47-runtime/dsh-gpui`: sha256 `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`, size `59187744`, mtime `2026-11-28T22:54:46-0800`

Correction after direct shell stat: the manifest/probe authoritative sizes are in `binary-verification.json`; the hashes matched the manifest exactly. No unmanifested binary was launched.

Static inspection used `git show a70f8725f89a66a9ba425bb05e98adaf4003fe28:<path>` and `git grep <pattern> a70f8725f89a66a9ba425bb05e98adaf4003fe28 -- <paths>` only. The parent checkout branch was not switched. No product file was edited.

## What changed since fleet45

`relevant-diff.txt` and `file-drift.txt` are the mechanical comparison from fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273` to exact fleet47 candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28`.

- `rust/apps/dsh-gpui/src/plugin_manager.rs` is byte-identical.
- `rust/crates/boot/plugin-manager/src/units/u094c/operations.rs` is byte-identical.
- `rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs` is byte-identical.
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs` is byte-identical.
- `rust/apps/dsh-gpui/Cargo.toml` gained only `dsh-client-ui-subagent`, `notify`, and test `tempfile`; it still does not depend on `dsh-client-ui-plugin-market`.
- `manager.rs` changed in two narrow areas: a public `inventory_entries()` helper and a Loader-backed inventory facade, plus selection of that facade from the `loader` service (`manager.rs:354-404`, `1850-1899`, `2186-2199`). This is an inventory-population improvement, but it does not touch Discover composition, install progress/cancel/target resolution, registry classification, removal/update lifecycle, HMR production composition, validation-before-persistence, or generic config-ledger population.

Therefore the fleet45 defect conclusions were revalidated mechanically rather than copied. The only material improvement is live inventory projection; it does not close any of the sixteen fleet45 defects.

## Runtime serialization status

The lane created `runtime_probe.py`, which first verifies the manifest hashes and then uses atomic `mkdir /tmp/dsh47-runtime-lock` without deleting another lane's lock. The probe was started at about `2026-11-29T07:04:43Z`. At that point the runtime lock was continuously owned by other fleet47 lanes (`memory-base-light`, `attachment-picker-chips`, `right-sidebar-start-cards-residual`, then `memory-payload-node-attribution`). Lock ownership and launch outcome are recorded in `runtime-actions.jsonl` when available. This report does not claim GUI screenshot evidence unless a screenshot file is listed in `result.json` with hash and timestamp.

## Pass/fail matrix

| Surface | Result | Defect / evidence |
|---|---|---|
| binary manifest candidate/hash freshness | pass | Manifest candidate matches exact candidate; hashes recorded in `binary-verification.json` |
| fleet45 file drift mechanical comparison | pass | `file-drift.txt`, `relevant-diff.txt` |
| Discover tab composition | fail | PIM-001 residual |
| install progress/log events | fail | PIM-002 residual |
| install cancellation state machine | fail | PIM-003 residual |
| git/tarball install target resolution | fail | PIM-004 residual |
| registry inspection classification | fail | PIM-005 residual |
| removal lifecycle guards | fail | PIM-006 residual |
| version-list registry selection/classification | fail | PIM-007 residual |
| update target precheck | fail | PIM-008 residual |
| update progress/recovery | fail | PIM-009 residual |
| Git spec-host preflight | fail | PIM-010 residual |
| live HMR activation | fail | PAM-D1 residual |
| truthful overridden row result | fail | PAM-D2 residual |
| management bundle protection | fail | PAM-D3 residual |
| enable-time validation before persistence | fail | PAM-D4 residual |
| plugin-contributed settings visibility | fail | PAM-D5 residual |
| startup-only package publication | fail | PAM-D6 residual |
| bundle selection persistence write | static-pass | `manager.rs:943-947` writes bundles before `apply_reload`; runtime relaunch not claimed |
| row enablement persistent patch write | static-pass | `manager.rs:997-1015` calls `write_plugin_enabled`; `patch.rs:347-439` validates then atomically writes; runtime relaunch not claimed |
| actual GUI launch/relaunch persistence | see runtime note | no screenshot/persistence claim unless runtime artifacts exist |

## Defect revalidation details

### PIM-001 — critical — Discover tab composition — residual

Oracle: `packages/client/ui-plugin-market/src/client/index.ts:31-60` injects `slots`, `remote.pluginMarket`, and `remote.pluginRegistryProbe`, then registers tab id `discover` into `plugins.tab`.

Candidate: `rust/apps/dsh-gpui/Cargo.toml:12-86` contains `dsh-client-ui-plugin-manager` but no `dsh-client-ui-plugin-market`; `rust/apps/dsh-gpui/src/plugin_manager.rs:13-36` imports only plugin-manager and four hard-coded settings cards. `composition-ledger-grep.txt` shows no `PluginMarket`, `Discover`, or `ui_plugin_market` identifier in the GPUI composition. The market crate exists in the workspace, but absence from the application dependency/composition means the tab cannot be rendered.

Reproduction: open the GPUI Plugins panel and enumerate tabs. Only the built-in installed tab can exist; the oracle's Discover tab contribution is absent.

### PIM-002 — high — install progress/log events — residual

Oracle: `packages/boot/plugin-manager/src/index.ts:1039-1046` and `1223-1258` emits oracle-shaped registry attempt/progress/log output.

Candidate: `manager.rs:1047-1050` emits only `{"phase":"installing"}`; `PLUGIN_MANAGER_INSTALL_LOG_EVENT` occurs only at its declaration (`manager.rs:1790`); `operation_options()` (`manager.rs:207-216`) leaves `on_output` at the operations default `None` (`operations.rs:103-113`). `operations.rs` is byte-identical to fleet45.

### PIM-003 — high — cancellation state machine — residual

Oracle: `packages/boot/plugin-manager/src/index.ts:1104-1105`, `1135-1148` distinguishes applying/too-late and settles cancellation after process exit/restoration.

Candidate: `applying` is initialized false at `manager.rs:1056`; exact-candidate grep finds no assignment of `applying=true`. `cancel_install` (`manager.rs:1276-1293`) emits `cancelling`, sets the cancellation flag, and immediately returns `Cancelled`. Consequently post-pnpm cancellation can never be `TooLate`, and pnpm-time cancellation does not wait for the oracle's settlement semantics.

### PIM-004 — critical — Git/tarball install target resolution — residual

Oracle: `packages/boot/plugin-manager/src/index.ts:1081-1090` infers exactly one changed target from before/after package state.

Candidate: after successful install, `manager.rs:1136-1159` uses caller `expected`, parsed registry/path names, or `dependencies.keys().last()`. Git and tarball specs have no parsed package name in this code path, and exact target validation in `operations.rs:927-1034` remains conditional on caller-provided `expected`. With `zzz-existing` alphabetically last, installing `aaa-plugin` by Git/tarball without an internal expected hint still selects `zzz-existing`.

### PIM-005 — high — registry inspection classification — residual

Oracle: `packages/boot/plugin-manager/src/index.ts:663-674`, `897-925` retains accurate per-registry attempts and network/not-found classification.

Candidate: `manager.rs:805-870` drops transport errors with `let Ok(answer) = answer else { continue }` at line 821, collapses nonzero/malformed outcomes into `NotFound` at lines 866-870, and uses mere presence of `/dsh/bundle` (`manager.rs:771`) rather than the oracle's non-null object semantics.

### PIM-006 — critical — removal lifecycle guards and post-remove reload/publication — residual

Oracle: `packages/boot/plugin-manager/src/index.ts:1156-1187` refuses stop-profile/bundle-in-use cases and applies post-remove publication/reload semantics.

Candidate: `remove_bundle` (`manager.rs:1308-1355`) checks only presence/removability, disables through `set_bundle_enabled`, runs `pnpm remove`, emits changed, and returns. There is no stop-profile or fiber-active `bundle-in-use` branch and no post-remove reload/publication. This file portion is unchanged from fleet45.

### PIM-007 — high — listVersions registry selection/classification — residual

Oracle: `packages/boot/plugin-manager/src/index.ts:679-724` uses `registryFor(name, options?.registry)` (including process-recorded install source) and a detail-read refusal aborts the list with attempts.

Candidate: `manager.rs:1407-1415` builds the plan only from explicit options/configured defaults; it never consults `installed_from`. Detail lookup transport/parse failures `break` at `manager.rs:1487-1490`, but the function still returns `PluginVersionList::Listed` at `manager.rs:1516-1522`, producing a truncated successful list.

### PIM-008 — critical — registry update target precheck — residual

Oracle: `packages/boot/plugin-manager/src/index.ts:727-766` documents and performs registry target existence/bundle/compatibility checks before mutation; the helper is implemented at `853-875`.

Candidate: `update_bundle` validates semver ordering and Git-pin shape (`manager.rs:1570-1639`) but performs no registry existence, bundle declaration, or compatibility check before mutation. Under HMR it calls `remove_bundle` at `manager.rs:1672` before `install_bundle`. A nonexistent/non-bundle newer version can therefore remove the working installed bundle first.

### PIM-009 — critical — update progress/recovery semantics — residual

Oracle: `packages/boot/plugin-manager/src/index.ts:746-807` emits `plugin-manager/update-state` steps and refuses unreachable Git updates before removal, with recovery semantics.

Candidate: `PLUGIN_MANAGER_UPDATE_STATE_EVENT` occurs only at declaration (`manager.rs:1792`); exact grep finds no emit calls. `update_bundle` (`manager.rs:1534-1745`) still has no Git reachability precheck, no enable-failure cleanup equivalent, and restore uses caller-supplied/current options rather than oracle previous-registry restoration semantics.

### PIM-010 — high — Git spec-host preflight — residual

Oracle: `packages/boot/plugin-manager/src/index.ts:1000-1046` checks spec-host readability before invoking pnpm and classifies `failedAt=spec-host` with diagnostics.

Candidate: `git_transport.rs:52-75` implements `choose_git_transport_with`, but exact-candidate grep shows it is exported and never invoked by `manager.rs`. Installation proceeds directly to `pnpm add` at `manager.rs:1093-1100`. The file is byte-identical to fleet45.

### PAM-D1 — high — live HMR activation — residual

Oracle: `packages/bundle/base/cordis.patch.yml:27-30` composes HMR in the relevant product profile; `packages/boot/plugin-manager/src/index.ts:1357-1366` calls `hmr.reconcileProfile`.

Candidate: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:262-265` still legacy-admits `@deepseek-ai/dsh-hmr` as “pending native factory implementation.” `hmr-grep.txt` finds no native HMR factory composition. `PluginManagerPlugin` can use only a concrete native `dsh_boot_hmr::Hmr` service (`manager.rs:2169-2184`), so the legacy JS service cannot activate live HMR even when present in the composition.

### PAM-D2 — high — truthful overridden row result — residual

Oracle: `packages/boot/plugin-manager/src/index.ts:937-946` writes, reloads, rereads the row, and returns `overridden` when a higher-priority layer prevents the desired state under HMR.

Candidate: `manager.rs:997-1015` writes/reloads and returns without rereading row state. Exact grep finds `ChangeApplication::Overridden` in UI/tool messaging but no assignment in the manager. The new Loader inventory does not add the missing post-write comparison.

### PAM-D3 — high — management bundle protection — residual

Oracle: `packages/boot/plugin-manager/src/index.ts:1291-1293` refuses disabling a bundle that contains plugin-manager/HMR or the owner entry.

Candidate: `set_bundle_enabled` (`manager.rs:876-963`) directly removes the bundle name from the selected list at lines 938-940 and persists at lines 943-947. Although `list_bundles` computes a read-only reason for display (`manager.rs:596-603`), the enforcement operation never consults it, so direct Remote callers can bypass the protection.

### PAM-D4 — high — enable-time validation before persistence — residual

Oracle: `packages/boot/plugin-manager/src/index.ts:1278-1289` validates platform, compatibility, and composed bundle rows before writing the selection.

Candidate: `set_bundle_enabled` (`manager.rs:895-930`) checks only that the package manifest is readable and that `dsh.bundle.patch` exists. It writes the selection at lines 943-947 without platform/compatibility/composed-row validation. The validators imported at `manager.rs:24-28` are used for listing/reporting, not for this pre-persistence gate.

### PAM-D5 — high — plugin-contributed settings/configuration visibility — residual

Oracle: `packages/client/ui-plugin-manager/src/client/config-ledger.ts:52-88` generically populates contributed bundle/row/settings entries; `PluginManagerPage.tsx:725-731`, `848-854` renders those ledger entries.

Candidate: GPUI starts with `ConfigLedger::default()` (`rust/apps/dsh-gpui/src/plugin_manager.rs:485`), fills only `ledger.items` with four hard-coded official entries (`plugin_manager.rs:777-826`), and renders those hard-coded cases (`plugin_manager.rs:1406-1510`). No generic `plugins.row.config`, `plugins.bundle.config`, or `settings.section` ledger population exists.

### PAM-D6 — medium — startup-only/no-HMR package-resolution publication — residual

Oracle: `packages/boot/plugin-manager/src/index.ts:1326-1349` refreshes package resolution before reload in startup-only/no-HMR mode.

Candidate: `apply_reload` (`manager.rs:248-270`) either invokes native HMR or validates composed rows; it has no `refresh_packages`/`pluginPackages.refresh` equivalent. Because PAM-D1 leaves production effectively no-HMR, installed/enabled package resolution is not truthfully republished before restart-required results.

## Fleet45 overlap counts

- fixed: 0
- residual: 16
- stale: 0
- new: 0

No fleet45 defect was closed by the wave26/central-eb changes. The inventory facade change is an improvement outside the sixteen defect closures: it can make rows visible/addressable in principle, but it does not fix activation truthfulness, HMR, validation, protection, or publication defects. Runtime relaunch persistence remains unclaimed unless separately evidenced by the runtime probe artifacts.
