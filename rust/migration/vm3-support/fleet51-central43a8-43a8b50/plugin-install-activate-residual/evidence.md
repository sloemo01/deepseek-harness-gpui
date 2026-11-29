# fleet51 plugin-install-activate-residual evidence

Lane: `plugin-install-activate-residual`  
Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (`gpui-rust-rewrite` exact snapshot)  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`/Users/devin/repos/deepseek-harness`)  
Verdict: **fail**. 15 fleet45 defects are residual, 1 is changed/partially fixed but still open in production semantics, and no new lane-scoped defect was proven.

## Freshness and method

- Runtime manifest `/Users/devin/dsh-fleet51-runtime/build-manifest.json` names exact candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`, built at `2026-11-29T09:24:01.185045+00:00`, build exit 0.
- Verified hashes exactly match the manifest:
  - `dsh` `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, 58,126,752 bytes, mtime `2026-11-29T09:24:01.009701+00:00`.
  - `dsh-gpui` `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, 59,335,840 bytes, mtime `2026-11-29T09:24:01.073174+00:00`.
- Every candidate citation came from `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>` or exact-commit `git grep`; the mutable parent checkout was not used as authority.
- `operations.rs`, `registry.rs`, `versions.rs`, and `rust/apps/dsh-gpui/src/plugin_manager.rs` are byte-identical to fleet45 candidate `94dca891...` (`file-drift.txt`). `manager.rs` changed mainly around removal/inventory; `Cargo.toml` and `inventory.rs` changed without adding market composition or native HMR.
- Runtime probe `runtime_probe.py` verifies the binaries, then waits for the mandated mkdir serialization lock before starting any `dsh`/GUI process. It did not steal the lock; after waiting for earlier owners it acquired, measured, cleaned up, and released it. See `runtime-actions.jsonl` and the completed runtime addendum below.

## Central remediation that did land

1. The desktop Host now exposes the booted manager through the oracle 15-method `pluginManager` unary namespace: `rust/apps/dsh/src/desktop.rs:179-193`, `rust/apps/web/src/backend.rs:4678-4736`, and argument adaptation at `rust/apps/dsh/src/desktop_remote.rs:41-80`.
2. Forwarded-event transport composition now exists: `desktop.rs:365-371` mounts `ApiRemotesPlugin`; `rust/crates/api/remotes/src/units/u010b/remote_events.rs` allowlists `plugin-manager/changed`, `install-log`, `install-state`, and `update-state`.
3. Removal now has the oracle-shaped stop-profile and bundle-in-use guards and a second post-remove reconciliation attempt at `manager.rs:1401-1464`.

These are transport/lifecycle improvements only. They do not close the missing manager emissions, preflight, target inference, validation, HMR, or publication defects.

## Pass/fail matrix

| Surface | Result | Evidence |
|---|---|---|
| binary manifest candidate/hash freshness | pass | manifest commit/hash/size/mtime match both binaries |
| exact oracle/candidate static comparison | pass | exact-commit source extraction; oracle commit recorded |
| desktop pluginManager unary Remote namespace | pass/new remediation | `desktop.rs:179-193`; `backend.rs:4678-4736`; `desktop_remote.rs:41-80` |
| plugin-manager forwarded-event transport | pass/new remediation | `desktop.rs:365-371`; remote event allowlist includes all four plugin-manager events |
| Discover tab composition | fail | PIM-001 |
| install progress/log events | fail | PIM-002 |
| install cancellation state machine | fail | PIM-003 |
| git/tarball install target resolution | fail | PIM-004 |
| registry inspection classification | fail | PIM-005 |
| removal lifecycle guards/publication | changed, still open | PIM-006 |
| version-list registry selection/classification | fail | PIM-007 |
| update target precheck | fail | PIM-008 |
| update progress/recovery | fail | PIM-009 |
| Git spec-host preflight | fail | PIM-010 |
| live HMR activation | fail | PAM-D1 |
| overridden row enablement reporting | fail | PAM-D2 |
| management bundle protection | fail | PAM-D3 |
| enable-time validation before persistence | fail | PAM-D4 |
| plugin-contributed settings/config visibility | fail | PAM-D5 |
| startup-only package publication | fail | PAM-D6 |
| bundle selection persistence write | static pass with defect | write exists at `manager.rs:226-265,983-1008`; pre-write validation remains defective (PAM-D4) |
| row enablement patch persistence write | static pass with defect | `manager.rs:1011-1068`; `patch.rs:347-439`; overridden reporting remains defective (PAM-D2) |
| actual GUI relaunch/persistence screenshot | pass/control | lock acquired/released; CLI activation persisted true; backend ready; screenshots captured; see runtime addendum |

## Defect revalidation

### PIM-001 — GPUI still does not compose the plugin-market Discover surface (critical; residual)

- Oracle: `packages/client/ui-plugin-market/src/client/index.ts:35-57` contributes `plugins.tab` id `discover`.
- Candidate: `rust/apps/dsh-gpui/Cargo.toml:41` depends only on `dsh-client-ui-plugin-manager`; exact grep finds `dsh-client-ui-plugin-market` only in the market crate's own manifest. `rust/apps/dsh-gpui/src/plugin_manager.rs` is byte-identical to fleet45.
- Reproduction: open GPUI Plugins and enumerate tabs. Discover cannot exist because the crate is not composed.

### PIM-002 — Install log stream and oracle-shaped attempt/progress events remain absent (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:982-1048` announces registry attempts; `1223-1258` streams output chunks.
- Candidate: `manager.rs:211-220` leaves `on_output` at its default `None`; `manager.rs:1088-1090` emits only initial `installing`; exact grep finds `PLUGIN_MANAGER_INSTALL_LOG_EVENT` only at declaration `manager.rs:1906`.
- Reproduction: start an install with requestId and subscribe to install-state/install-log; no oracle attempt sequence or output chunks appear.

### PIM-003 — Cancellation still cannot report too-late and confirms before settlement (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1104-1105,1133-1148` enters applying, returns too-late there, and otherwise waits for settlement/restoration.
- Candidate: `manager.rs:1097` initializes `applying:false`; exact grep shows no true assignment. `cancel_install` at `manager.rs:1317-1335` emits cancelling, flips cancellation, and immediately returns Cancelled.
- Reproduction: cancel after pnpm during apply (TooLate impossible), or cancel during pnpm and compare immediate confirmation with oracle settlement behavior.

### PIM-004 — Git/tarball install target resolution remains wrong (critical; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1081-1090` diffs before/after dependencies and requires exactly one target.
- Candidate: `manager.rs:1177-1200` falls back to `dependencies.keys().last()` when no expected/parsed name exists. `operations.rs:927-1034` validates expected packages only when `options.expected` was supplied.
- Reproduction: with `zzz-existing` alphabetically last, install Git/tarball `aaa-plugin` without an expected hint; Rust can select `zzz-existing`.

### PIM-005 — Registry inspection still collapses transport/parse outcomes (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:663-674,897-925` classifies not-found/network/unknown and records accurate attempts.
- Candidate: `manager.rs:929` discards every `Err(view_profile_package)` with `continue`; nonzero/malformed outcomes fall through to final NotFound at `manager.rs:974-978`.
- Reproduction: use an unreachable primary registry or malformed view output; accurate network/unknown reasons and registry attribution are absent.

### PIM-006 — Removal lifecycle is changed/partially fixed, but publication remains open (critical; changed-residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1156-1187` guards stop-profile/bundle-in-use and publishes/reloads after removal; `1326-1349` owns startup-only package refresh.
- Candidate improvement: `manager.rs:1401-1414` now implements stop-profile; `manager.rs:1427-1435` implements bundle-in-use; `manager.rs:1459-1464` reconciles again after `pnpm remove`.
- Remaining impairment: production HMR is still unusable (PAM-D1), and the no-HMR branch never refreshes/publishes `pluginPackages` (PAM-D6), so actual oracle post-remove publication is still not achieved.
- Classification: **changed/partially fixed**, not a clean fixed defect.

### PIM-007 — listVersions still ignores original install registry and truncates detail failures (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:692-724,883-925` uses `registryFor(name, ...)`, classifies attempts, and refuses the whole list when a selected version detail fails.
- Candidate: `manager.rs:1523-1530` builds only caller/configured registries; `installed_from` is never consulted. `manager.rs:1603-1605` breaks detail lookup on transport/parse failure and `manager.rs:1632-1638` still returns Listed.
- Reproduction: install from a custom registry then list versions without explicit registry; force one detail failure and observe a truncated successful list.

### PIM-008 — Registry update target is still not checked before destructive mutation (critical; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:763-766,853-875` checks existence, bundle declaration, and compatibility before mutation.
- Candidate: `manager.rs:1686-1755` validates semver/Git shape only; `manager.rs:1788-1810` removes before installing/checking the registry target.
- Reproduction: update to a nonexistent/non-bundle/incompatible newer version; the installed bundle can be removed before failure.

### PIM-009 — Update progress/events, Git precheck, cleanup, and correct restore registry remain absent (critical; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:746-807` emits checking/removing/installing/restoring, prechecks Git reachability, removes enable-failed targets, and restores through previousRegistry.
- Candidate: exact grep finds `PLUGIN_MANAGER_UPDATE_STATE_EVENT` only at declaration `manager.rs:1908`; `manager.rs:1836-1845` restores with `options.registry`, not `installed_from`/previousRegistry, and no enable-failure cleanup exists.
- Reproduction: subscribe to update-state or update a Git bundle with an unreachable host; no oracle stream/precheck behavior occurs.

### PIM-010 — Oracle Git connection/transport preflight remains dead production code (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1000-1046` checks GitHub connectivity and chooses transport before pnpm.
- Candidate: `u094a/git_transport.rs:52-75` exists, but exact grep finds no production manager invocation; `manager.rs:1105-1141` proceeds directly to registry/pnpm attempts.
- Reproduction: install a GitHub spec while github.com is blocked; oracle stops at spec-host before pnpm, Rust proceeds to pnpm.

### PAM-D1 — Production live HMR activation remains impossible for the Rust manager (high; residual)

- Oracle: `packages/bundle/base/cordis.patch.yml:27-30` mounts `@deepseek-ai/dsh-hmr`; plugin manager calls `hmr.reconcileProfile` at `index.ts:1357-1366`.
- Candidate: `inventory.rs:434-437` still explicitly legacy-admits `@deepseek-ai/dsh-hmr` pending native factory implementation. `manager.rs:2286-2302` requires concrete `dsh_boot_hmr::Hmr`; a legacy JS service cannot satisfy that typed lookup. The native `HmrPlugin` crate exists but is not registered as the production factory for that module.
- Reproduction: toggle a plugin/bundle in a standard profile; oracle can live-apply, Rust behaves as no-HMR.

### PAM-D2 — setPluginEnabled never reports overridden (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:937-946` rereads the row and returns overridden when effective state differs under HMR.
- Candidate: `manager.rs:1038-1058` writes/reloads/emits/returns without rereading; exact grep finds no `ChangeApplication::Overridden` assignment.
- Reproduction: force the opposite row state in a higher-priority layer and call setPluginEnabled.

### PAM-D3 — Protected management bundles can still be disabled through mutation API (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1291-1317` refuses management-required disablement.
- Candidate: `manager.rs:983-1008` contains no management-required guard in `set_bundle_enabled`; read-only metadata computed for listing is not enforced.
- Reproduction: call `pluginManager/setBundleEnabled enabled=false` for a bundle containing plugin-manager or hmr; Rust can persist removal.

### PAM-D4 — Enable-time semantic validation still occurs after persistence or not at all (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1278-1289` validates platform, compatibility, and composed rows before writing selection.
- Candidate: `manager.rs:226-265` checks only readable manifest/patch presence before `write_profile_bundles`; `manager.rs:983-1008` persists first and only then calls `apply_reload`.
- Reproduction: enable an unsupported/incompatible/malformed-patch bundle; Rust can persist the bad selection before failure.

### PAM-D5 — Plugin-contributed settings/configuration visibility is still absent in GPUI (high; residual)

- Oracle: `packages/client/ui-plugin-manager/src/client/config-ledger.ts:52-88` projects `plugins.item`, `plugins.bundle.config`, `plugins.row.config`, and `settings.section`.
- Candidate: `rust/apps/dsh-gpui/src/plugin_manager.rs:777-826` populates only `ledger.items` with hard-coded official entries; `1406-1510` renders only those four cards. Exact grep finds no `ledger.bundles`, `ledger.rows`, or `ledger.sections` assignment.
- Reproduction: install/enable a bundle contributing config slots; the contribution is invisible.

### PAM-D6 — Startup-only package-resolution publication remains missing (medium; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1326-1349` refreshes package resolution before reload when HMR is absent.
- Candidate: `manager.rs:356-379` either invokes HMR or validates composed rows; it never refreshes/publishes `pluginPackages`. The `pluginPackages` retrieval at `manager.rs:2303-2305` is inventory metadata projection, not publication.
- Reproduction: enable/remove a bundle in a startup-only profile; oracle refreshes runtime resolution before restart-required reporting, Rust does not.

## Artifact guide

- `result.json` — machine-readable verdict, matrix, defects, classifications, runtime state, constraints.
- `candidate-key-excerpts.txt`, `oracle-key-excerpts.txt`, `remote-surface-excerpts.txt` — exact numbered source evidence.
- `mechanical-grep.txt`, `mechanical-semantic-grep.txt` — exact-commit absence/presence checks.
- `file-drift.txt`, `relevant-diff-stat.txt`, `manager-diff-head.txt`, `gpui-cargo.diff` — fleet45-to-candidate drift evidence.
- `freshness-runtime.log`, `binary-verification.json`, `runtime-actions.jsonl`, `runtime_probe.py`, runtime logs/screenshots if produced — runtime freshness/serialization evidence.
- `commands.log` — principal commands.

No product source was edited; no commit/push/PR/branch switch; no cargo build/test/dependency install; no binaries, node_modules, payload caches, extraction trees, target dirs, or large runtime state were copied into artifacts.

## Runtime validation addendum (completed before finalization)

The runtime probe acquired `/tmp/dsh51-runtime-lock` at `2026-11-29T09:44:30.832196Z` without stealing it and released it at `2026-11-29T09:44:58.641100Z` after killing process tree `[13198, 13320, 13197]` and deleting the isolated temporary home.

- CLI launch `/Users/devin/dsh-fleet51-runtime/dsh plugin --profile fleet51plug add /tmp/dsh51-plugin-install-activate-residual/pkg`: launch `2026-11-29T09:44:30.836634Z`, finish `2026-11-29T09:44:31.103598Z`, exit 0. `cli-install-analysis.json` records `activation_persisted: true`; `cli-install-profile-package.json` shows dependencies `aaa-fleet51-plugin: link:...` and profile bundles `[@deepseek-ai/dsh-base, aaa-fleet51-plugin]`. This is a positive activation-persistence control, not evidence that oracle install semantics are complete.
- GUI launch `/Users/devin/dsh-fleet51-runtime/dsh-gpui`: launch `2026-11-29T09:44:31.104543Z`, pid 13197, backend Ready observed `2026-11-29T09:44:46.240118Z`.
- Screenshots: `01-initial.png` at `2026-11-29T09:44:52.887981Z`; `02-plugins-panel.png` at `2026-11-29T09:44:57.541421Z`. The Plugins screenshot visibly has no oracle Discover/Installed tab strip and reports `Could not read all plugins, possibly due to a network problem`, corroborating PIM-001's composition finding. Because the static composition absence is already mechanical, the network error is not needed as a defect claim.
- Probe exit code is 0. No runtime process was left running by this lane and the runtime lock was removed by its owner.
