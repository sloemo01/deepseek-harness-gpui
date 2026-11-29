# plugin-install-matrix validation evidence

- Lane: `plugin-install-matrix`
- Status: **fail**
- Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`
- TypeScript oracle commit used read-only: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Generated: `2026-11-29T03:44:58Z`
- Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/plugin-install-matrix`

## Freshness and runtime constraint

- `/Users/devin/dsh-fleet40-runtime/build-manifest.json` was absent at `2026-11-29T03:37:00Z` at `2026-11-29T03:41:54Z`, and again at `2026-11-29T03:45:27Z`; `/Users/devin/dsh-fleet40-runtime` itself did not exist.
- No runtime binary was launched and no screenshot was captured. `binary_built_at`, launch, and screenshot timestamps are intentionally empty in `result.json`. No stale binary was used as evidence.
- The parent checkout HEAD (`57a22bc1c9747bb065bf72aa8a7435697f503641`) differed from the exact central commit, so Rust evidence was extracted read-only with `git archive` directly from `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` into `central-src/`.
- Static defects below are decisive independent of runtime. Runtime rows that needed a fresh binary are marked `blocked-runtime`, not passed.
- No cargo build, broad test suite, dependency install, product edit, commit, push, branch switch, worktree, or UI lock was used.

## Mechanical oracle comparison matrix

| Matrix case | Result | Defects | Notes |
| --- | --- | --- | --- |
| `discover.market_tab_presence` | **fail-static** | PIM-001 |  |
| `discover.index_search_sources_details_errors` | **blocked-runtime** | PIM-001 | Native store/backend units exist, but no GPUI composition and no fresh binary/manifest; runtime central-index behavior unvalidated. |
| `inspect.invalid_path_already_installed_not_a_bundle` | **fail-static** | PIM-005 | simple branches exist, but exact oracle error semantics are not preserved; bundle detection also treats any present dsh.bundle value as valid rather than requiring an object |
| `inspect.registry_success_and_registry_error_classification` | **fail-static** | PIM-005 |  |
| `install.registry_happy_path_and_fallback` | **fail-static** | PIM-002, PIM-003 | pnpm fallback loop exists, but oracle progress/log/cancellation evidence cannot be produced correctly |
| `install.path_happy_path` | **blocked-runtime** | PIM-002, PIM-003 | core pnpm path exists; no fresh binary for end-to-end validation |
| `install.git_or_tarball_happy_path` | **fail-static** | PIM-004, PIM-010 |  |
| `install.cancel_running_and_too_late` | **fail-static** | PIM-003 |  |
| `install.error_network_notfound_spechost_notbundle_incompatible` | **fail-static** | PIM-002, PIM-005, PIM-010 |  |
| `remove.not_removable` | **pass-static** | — | both implementations reject missing/non-removable rows with not-removable; no runtime validation claimed |
| `remove.enabled_or_running_bundle` | **fail-static** | PIM-006 |  |
| `remove.pnpm_failure` | **blocked-runtime** | PIM-006 | failure branch exists but lifecycle guards/reload diverge; no fresh runtime proof |
| `update.list_versions_success` | **fail-static** | PIM-007 |  |
| `update.list_versions_network_notfound_unknown` | **fail-static** | PIM-007 |  |
| `update.check_nonexistent_notbundle_incompatible` | **fail-static** | PIM-008 |  |
| `update.no_hmr_overinstall` | **fail-static** | PIM-008, PIM-009 |  |
| `update.hmr_remove_install_restore` | **fail-static** | PIM-009 |  |
| `update.progress_events` | **fail-static** | PIM-009 |  |

## Defects and exact references

### PIM-001 — GPUI has no integrated plugin-market Discover surface (critical)

- Oracle reference: `packages/client/ui-plugin-market/src/client/index.ts:35-57`
- Rust reference at central commit: `rust/apps/dsh-gpui/Cargo.toml:12-44; rust/apps/dsh-gpui/src/plugin_manager.rs:13-32`
- Reproduction: Open the GPUI Plugins page in a fresh build and enumerate tabs. Discover cannot appear: the application neither depends on nor composes the native market crate. Static repro: grep -RInE "ui_plugin_market|ui-plugin-market|DiscoverController|pluginMarket" rust/apps/dsh-gpui returns no matches at the central commit.
- Impact: Market discovery, market install/update entry points, source editing, market error states, and central-index browsing are absent in GPUI.
- Evidence:
  - central-src/rust/apps/dsh-gpui/Cargo.toml:12-44 lists dsh-client-ui-plugin-manager but no dsh-client-ui-plugin-market
  - central-src/rust/apps/dsh-gpui/src/plugin_manager.rs:13-32 imports only plugin-manager crates; mechanical grep found no ui-plugin-market/DiscoverController/pluginMarket reference in rust/apps/dsh-gpui
  - oracle packages/client/ui-plugin-market/src/client/index.ts:35-57 contributes a `discover` tab into `plugins.tab`

### PIM-002 — Install log stream is never emitted and install-state events are not oracle-shaped (high)

- Oracle reference: `packages/boot/plugin-manager/src/index.ts:1039-1046,1223-1258`
- Rust reference at central commit: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1040-1043,1082-1123,1781-1785`
- Reproduction: Start any install with a requestId and subscribe to plugin-manager/install-state and plugin-manager/install-log. The Rust manager cannot produce the oracle log stream and does not emit per-registry attempt objects.
- Impact: Install progress/log UI cannot represent central-registry attempts, failures, or completion faithfully.
- Evidence:
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1040-1043 emits one bare installing event before the registry loop
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1082-1123 runs registry attempts without emitting attempt metadata
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1781-1785 declares PLUGIN_MANAGER_INSTALL_LOG_EVENT, but grep shows the constant has no use other than its declaration
  - oracle packages/boot/plugin-manager/src/index.ts:1039-1046 announces every registry attempt with registry/index/total
  - oracle packages/boot/plugin-manager/src/index.ts:1223-1258 streams every pnpm output chunk and final exit as plugin-manager/install-log

### PIM-003 — Cancellation state machine cannot report too-late and confirms cancellation before settlement/restoration (high)

- Oracle reference: `packages/boot/plugin-manager/src/index.ts:1104-1105,1133-1148`
- Rust reference at central commit: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1047-1050,1268-1287`
- Reproduction: Use an HMR facade whose reconcile step is slow, start an install with requestId, and cancel while activation is applying. Expected `too-late`; Rust reads applying=false forever. During pnpm, cancel returns `cancelled` immediately rather than only after process exit and file restoration.
- Impact: Clients can believe files are restored while mutation is still active, and cancellation correctness in the install matrix fails.
- Evidence:
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1047-1050 initializes applying=false
  - grep over the file finds no assignment that ever sets applying=true
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1268-1287 returns Cancelled immediately after setting a flag
  - oracle packages/boot/plugin-manager/src/index.ts:1104-1105 enters and announces applying
  - oracle packages/boot/plugin-manager/src/index.ts:1133-1148 returns too-late during applying and awaits control.result before confirming cancelled

### PIM-004 — Git/tarball installs select the alphabetically last dependency instead of the dependency that changed (critical)

- Oracle reference: `packages/boot/plugin-manager/src/index.ts:1081-1090`
- Rust reference at central commit: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1127-1152`
- Reproduction: In a profile whose last alphabetical dependency is `zzz-existing`, install a Git or tarball package named `aaa-plugin`. After pnpm succeeds, the Rust manager chooses `zzz-existing` as the installed bundle and attempts to enable/report it.
- Impact: Git/tarball installation can enable/report the wrong bundle or fail unrelated rows; matrix git/tarball states fail.
- Evidence:
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1127-1152 derives no name for Git/tarball and falls back to dependencies.keys().last()
  - oracle packages/boot/plugin-manager/src/index.ts:1081-1090 diffs before/after dependencies and fails ambiguous-install unless exactly one target changed

### PIM-005 — Registry inspection collapses network/unknown/not-found outcomes and continues indiscriminately (high)

- Oracle reference: `packages/boot/plugin-manager/src/index.ts:147-155,663-674,897-925`
- Rust reference at central commit: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:764-769,799-863`
- Reproduction: Configure an unreachable primary registry and inspect a package. With one registry the oracle reports network with the registry attempt/reason; Rust reports not-found (`no registry names <spec>`). Transport-level errors are also omitted from the attempts list.
- Impact: Discover/install preflight error states are wrong for central-registry outages, timeouts, malformed output, and mirror sync misses.
- Evidence:
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:799-863 silently continues transport errors and eventually returns NotFound for every failure
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:764-769 treats any present `/dsh/bundle` JSON value as a bundle; oracle packages/boot/plugin-manager/src/index.ts:147-155 requires `dsh.bundle` to be a non-null object
  - oracle packages/boot/plugin-manager/src/index.ts:663-674 delegates to askRegistries
  - oracle packages/boot/plugin-manager/src/index.ts:897-925 classifies not-found/network/unknown, records every attempt with reason, and only continues when failure attribution is registry

### PIM-006 — Removal omits stop-profile and bundle-in-use safety guards and skips the post-remove reload (critical)

- Oracle reference: `packages/boot/plugin-manager/src/index.ts:1156-1187`
- Rust reference at central commit: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1300-1360`
- Reproduction: Without an HMR service, start a profile containing a removable bundle and call removeBundle for it. Oracle returns error code stop-profile; Rust proceeds to disable and delete the dependency. With rows still fiber-active under HMR, oracle returns bundle-in-use; Rust has no equivalent check.
- Impact: Removal can delete code underneath running plugins and leave lifecycle state inconsistent.
- Evidence:
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1300-1360 disables then directly runs pnpm remove; no stop-profile or bundle-in-use branch exists
  - oracle packages/boot/plugin-manager/src/index.ts:1156-1187 refuses stop-profile without HMR when the bundle/rows are running, refuses bundle-in-use, and publishes/reloads after successful removal

### PIM-007 — listVersions ignores the original install registry, misclassifies registry failures, and can return partial version metadata as success (high)

- Oracle reference: `packages/boot/plugin-manager/src/index.ts:692-724,883-925`
- Rust reference at central commit: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1400-1515`
- Reproduction: Install a package from a custom registry, restart neither process nor memory, then call listVersions without an explicit registry. Oracle first asks the same custom registry; Rust asks only configured defaults. Also make one version detail read fail: oracle refuses; Rust returns a truncated successful list.
- Impact: Update discovery can miss central/custom-registry versions or present incomplete/errorful data as authoritative.
- Evidence:
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1400-1407 builds the plan only from caller/configured registries; installed_from is never consulted
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1427-1434 silently drops transport errors and labels every nonzero exit NotFound
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1480-1483 breaks out of detail lookups but still returns Listed at 1509-1515
  - oracle packages/boot/plugin-manager/src/index.ts:692-724 uses registryFor and refuses the whole list when any selected version detail read fails
  - oracle packages/boot/plugin-manager/src/index.ts:883-925 defines registryFor plus classified fallback semantics

### PIM-008 — Registry update target is not checked before mutation (critical)

- Oracle reference: `packages/boot/plugin-manager/src/index.ts:763-766,853-875`
- Rust reference at central commit: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1563-1648`
- Reproduction: With HMR enabled, update an installed bundle to a synthetically newer version that does not exist or whose manifest has no dsh.bundle. Oracle fails at step=check before removal. Rust first removes the installed bundle, then attempts installation and recovery.
- Impact: Invalid central-registry update targets cause unnecessary destructive remove/restore cycles and can compound failure.
- Evidence:
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1563-1648 validates only semver shape/order and constructs name@version; no registry existence, bundle declaration, or compatibility check occurs before install/remove
  - oracle packages/boot/plugin-manager/src/index.ts:763-766 calls checkRegistryUpdate before mutation
  - oracle packages/boot/plugin-manager/src/index.ts:853-875 requires the target to exist, declare a bundle, and accept the running DSH version before anything changes

### PIM-009 — Update recovery/progress diverges: no update-state events, no Git unreachable precheck, no enable-failure cleanup, wrong restore registry (critical)

- Oracle reference: `packages/boot/plugin-manager/src/index.ts:746-807`
- Rust reference at central commit: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1527-1735`
- Reproduction: In an HMR host, update a Git bundle while its host is unreachable: oracle refuses before removal; Rust removes first. For a registry target that installs but fails enablement, oracle removes the target before restoring the prior version; Rust immediately installs the previous version over it. Subscribe for update-state: Rust emits none.
- Impact: Update failure recovery can leave the wrong package installed or restore through the wrong registry, and users see no step progress.
- Evidence:
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1527-1735 contains no emission of PLUGIN_MANAGER_UPDATE_STATE_EVENT (grep finds only the constant declaration)
  - central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1665-1723 removes before install without a Git host reachability precheck, never removes a target that reached enable then failed, and restores with options.registry rather than installed_from
  - oracle packages/boot/plugin-manager/src/index.ts:746-807 announces checking/removing/installing/restoring, checks unreachable Git hosts before removal, removes enable-failed targets, and restores using previousRegistry

### PIM-010 — Oracle Git connection/transport preflight is absent from the Rust install path (high)

- Oracle reference: `packages/boot/plugin-manager/src/index.ts:1009-1046`
- Rust reference at central commit: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1057-1123`
- Reproduction: Install a GitHub spec while outbound access to github.com is blocked. Oracle stops before pnpm with failedAt=spec-host and a streamed diagnostic; Rust proceeds directly to pnpm and attributes only the eventual pnpm failure.
- Impact: Spec-host error states and self-hosted Git transport behavior do not match the oracle matrix.
- Evidence:
  - mechanical grep of u094b/u094c found no checkGithubConnection/check_git/chooseGitTransport/choose_git_transport integration
  - oracle packages/boot/plugin-manager/src/index.ts:1009-1035 performs bounded GitHub connection checks, classifies spec-host failures, and streams the check as install-log
  - oracle packages/boot/plugin-manager/src/index.ts:1036-1046 chooses Git transport before pnpm add

## Oracle references used

- `packages/client/ui-plugin-market/src/client/index.ts:35-57` — oracle contributes the `discover` tab to `plugins.tab` and wires market/plugin-manager invalidation.
- `packages/boot/plugin-manager/src/index.ts:628-676` — oracle inspect behavior.
- `packages/boot/plugin-manager/src/index.ts:688-724` — oracle listVersions behavior.
- `packages/boot/plugin-manager/src/index.ts:746-807` — oracle update behavior, progress, removal, restore.
- `packages/boot/plugin-manager/src/index.ts:853-884` — oracle registry update precheck and original-registry selection.
- `packages/boot/plugin-manager/src/index.ts:897-925` — oracle classified registry fallback semantics.
- `packages/boot/plugin-manager/src/index.ts:940-1120` — oracle install behavior, target diffing, progress, cancellation bookkeeping.
- `packages/boot/plugin-manager/src/index.ts:1133-1187` — oracle cancellation and removal guards.
- `packages/boot/plugin-manager/src/index.ts:1223-1258` — oracle install-log streaming.

## Commands and raw static evidence

- Exact commands: `commands.log`
- Raw commit/manifest/grep evidence: `static-evidence.txt`
- Machine-readable result: `result.json`

## Cleanup

No temporary processes were started. The only writes are inside this artifact directory. `/tmp/dsh40-ui-lock` was never created because no GUI was driven.
