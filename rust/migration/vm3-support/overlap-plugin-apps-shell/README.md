# Overlap reconciliation: plugin/apps/shell

Lane audited: `devin/lane-plugin-apps-shell` in `/Users/devin/repos/deepseek-harness-gpui`.
Oracle inspected read-only: `/Users/devin/repos/deepseek-harness`.
Ownership inputs: `../ownership/dsh-ownership-report.md`, `../ownership/dsh-ownership-report.json`, `../ownership/lanes.json`, and `../ownership/shared-support-assignments.json`.

Generated artifacts:

- `validate_overlap.py` — read-only inventory generator; no builds and no git mutations.
- `overlap-report.json` — full machine-readable inventory, including per-file public symbols and per-scope oracle inventories.
- `overlap-files.csv` — exact current lane files inside support-owned scopes.

## Verified facts

### Ownership and branch drift

- The ownership report says `plugin-apps-shell` is a running fusion lane, branch `devin/lane-plugin-apps-shell`, with 2,940 retained residual LOC, 82,743 reassigned-to-support LOC, and 24 then-visible files in support scopes (`../ownership/dsh-ownership-report.md:13`).
- The report's lane head was `032efd9c1520d7f36d165b9372c0b28060f4e9ae`; the currently visible branch head is `90d254a557b00b3730e5567374975e2349ba5d28`. The branch advanced by four commits after the report snapshot. The current overlap set therefore has 29 files, not 24.
- The lane currently changes 57 files under `rust/`: 29 inside reassigned support scopes, 11 inside retained lane scopes, and 17 outside implementation scopes. The outside-scope set is 16 `Cargo.toml` files plus deletion of `rust/migration/shared-support-assignments.json`.
- There are 33 reassigned support scopes carved out of the original broad lane. The lane touches 17 and leaves 16 untouched. Retained lane scopes are `boot/cmdline`, `boot/config-editor`, `boot/hmr`, `extensions/creation-recommendations`, and `extensions/plugin-recommendations`.

### Exact current overlap inventory by owner

Counts are files inside reassigned implementation scopes on the visible lane branch. `A` means added relative to `origin/gpui-rust-rewrite`; `M` means modified.

#### `support-app-profiles` — 19 files

- `A rust/apps/cli/src/units/u019a/launch.rs` (+288)
- `M rust/apps/cli/src/units/u019a/mod.rs` (+250/-3)
- `A rust/apps/desktop-host/src/units/u019a/README.md` (+7)
- `A rust/apps/desktop-host/src/units/u019a/control_loop.rs` (+249)
- `M rust/apps/desktop-host/src/units/u019a/mod.rs` (+232/-3)
- `M rust/crates/bundle/acp-app/src/units/u103a/mod.rs` (+10/-3)
- `M rust/crates/bundle/base/src/units/u100a/mod.rs` (+10/-3)
- `M rust/crates/bundle/headless/src/units/u103a/mod.rs` (+10/-3)
- `M rust/crates/bundle/sdk-app/src/units/u100b/mod.rs` (+10/-3)
- `M rust/crates/bundle/sdk-minimal/src/units/u100b/mod.rs` (+10/-3)
- `M rust/crates/bundle/web-app/src/units/u099c/mod.rs` (+43/-3)
- `A rust/crates/bundle/web-app/src/units/u099c/startup.rs` (+323)
- `M rust/crates/preset/agent-preset-registry/src/units/u103b/mod.rs` (+406/-3)
- `M rust/crates/preset/agent-preset/src/units/u102a/mod.rs` (+47/-3)
- `M rust/crates/preset/persona/src/units/u103b/mod.rs` (+101/-3)
- `M rust/python/sdk-runtime/src/units/u018c/mod.rs` (+381/-3)
- `M rust/python/sdk/src/units/u018b/mod.rs` (+7/-3)
- `A rust/python/sdk/src/units/u018b/process.rs` (+191)
- `A rust/python/sdk/src/units/u018b/transport.rs` (+444)

#### `vm2-boot-plugin-system` — 5 files

- `A rust/crates/boot/app-boot/src/units/u093a/README.md` (+11)
- `A rust/crates/boot/app-boot/src/units/u093a/environment.rs` (+242)
- `M rust/crates/boot/app-boot/src/units/u093a/mod.rs` (+82/-3)
- `A rust/crates/boot/app-boot/src/units/u093a/presets.rs` (+154)
- `A rust/crates/boot/app-boot/src/units/u093a/profile.rs` (+475)

#### `vm2-desktop-shell` — 3 files

- `M rust/apps/desktop/src/units/u012a/mod.rs` (+111/-3)
- `A rust/apps/desktop/src/units/u012a/updates.rs` (+378)
- `A rust/apps/desktop/src/units/u012a/window.rs` (+257)

#### `support-plugin-vendor` — 2 files

- `M rust/crates/vendor/include/src/units/u102a/mod.rs` (+320/-3)
- `M rust/crates/vendor/loader/src/units/u101b/mod.rs` (+475/-3)

The five files present now but absent from the stale 24-file snapshot are `rust/apps/desktop-host/src/units/u019a/control_loop.rs`, `rust/python/sdk-runtime/src/units/u018c/mod.rs`, `rust/python/sdk/src/units/u018b/mod.rs`, `rust/python/sdk/src/units/u018b/process.rs`, and `rust/python/sdk/src/units/u018b/transport.rs`.

### Static behavior and completeness comparison

No compilation or execution was performed. The following is a source-level comparison of the visible lane branch with the TypeScript/Python oracle. It is not a comparison with support-lane file contents, because those local support outputs are not present on this VM.

| Scope | Lane behavior visible in Rust | Oracle surface not represented or only abstracted | Completeness assessment |
|---|---|---|---|
| `rust/apps/cli/src/units/u019a` | Argument parsing in `mod.rs` (`parse`, line 107); profile initialization, composition, environment setup, and boot helpers in `launch.rs` (`initialize_from_default` line 24, `prepare_profile` line 96, `launch_environment` line 160, `boot_profile` line 201). | Oracle has separate package-manager forwarding and executable/runtime details in `apps/cli/src/plugin.ts`, `installed-bin.ts`, `process-shutdown.ts`, `startup-diagnostics.ts`, `dump-config.ts`, and `dump-config-schema.ts`; the oracle argv resolver is `apps/cli/src/args.ts:146`. | Partial launcher core; not a complete CLI port. |
| `rust/apps/desktop-host/src/units/u019a` | Generic admission/state machine in `mod.rs` (`RequestAdmission` line 33, `update_tasks` line 73) and correlated control-channel loop in `control_loop.rs` (`read_message` line 18, `serve_control` line 34). | Oracle concrete services include credential receipt (`apps/desktop-host/src/authentication.ts`), process entrypoint/profile boot (`index.ts:21`, `runProfile` use at `index.ts:48`), active-task rules (`update-tasks.ts:16`, installer at line 28), quit inspection (`quit-inspection.ts:23`), drag-resource verification (`file-drag.ts:24`), platform session publication, diagnostics, CLI launching, and Windows signals. Lane defines a `DesktopServices` seam but does not implement those concrete adapters. | Control-plane skeleton with important behavior, but incomplete as a Desktop Host port. |
| `rust/apps/desktop/src/units/u012a` | Instance directory/single-instance handoff in `mod.rs` (`instance_directory` line 17, `claim_instance` line 35), install-stop generation checks (`stop_for_install` line 67), update channel/polling/policy types in `updates.rs` (`UpdateSchedule` line 72, `PolicyConfig` line 153), and quit/background-close decision machines in `window.rs` (`QuitConfirmation` line 91, `BackgroundNotice` line 159). | The oracle scope is 22,969 LOC and includes packaging, signing/notarization, update building/publication/rollback, IPC/preloads, tray, project/settings management, mandatory-update windows, welcome flow, platform integration, and host process supervision; see the oracle inventory in `overlap-report.json` and representative files such as `apps/desktop/src/update-coordinator.ts`, `main.ts`, `project-manager.ts`, `tray.ts`, and packaging scripts. | Very incomplete desktop shell port; useful mainly as policy/state-machine reference material. |
| `rust/crates/boot/app-boot/src/units/u093a` | Layered `.env` validation/snapshot in `environment.rs` (`environment` line 196), profile templates/init/composition in `profile.rs` (`init_profile` line 98, `compose_profile` line 384), native activation entrypoints in `mod.rs` (`boot` line 25, `boot_with` line 48), and preset factory registration in `presets.rs` (`register_presets` line 43). | Oracle `packages/boot/app-boot/src/profile.ts` has runtime-resolution data structures and package resolution (`RuntimeResolution` around line 121, `loadProfile` at line 728), retired-bundle/profile normalization, compatibility exemption handling, and `loadLayeredEnv` at `packages/boot/app-boot/src/index.ts:259`. Oracle `index.ts` also owns profile recomposition/reconciliation after line 340. Other absent oracle files include compatibility preflight, plugin compatibility, legacy links/resolver, service/worker bootstrap, startup diagnostics, and document/projector logic. | Significant composition/boot core, but not complete app-boot parity. |
| `rust/crates/bundle/*` and `rust/crates/preset/*` | Bundle units embed shipped patch files as constants; web startup parsing/service publication is in `web-app/startup.rs` (`parse_public_url` line 57, `register_web_startup` line 238). Preset registry revision retention and binding are in `agent-preset-registry/mod.rs` (`Registry` line 210, `bind` line 352); declaration/persona factories are small adapters. | Oracle preset registry has separate composition inventory, display, mounting, preset, and session modules (`packages/preset/agent-preset-registry/src/composition-inventory.ts`, `display.ts`, `mount.ts`, `preset.ts`, `session.ts`). | Useful embedded-data and startup/preset slices; preset behavior is partial. |
| `rust/python/sdk*` | `sdk-runtime` implements target/runtime discovery and resource validation entrypoints (`Target` line 18, `Runtime::locate` line 93, `download` line 146, `office_launch_args` line 180). `sdk` implements process launch plus generic newline JSON-RPC transport (`SdkProcess::start` line 50, `Client::request` line 109). | Oracle high-level `HarnessClient` includes initialize/session/resume/working-directory methods, subscriptions, user-question handling, notification tree filtering, and shutdown details (`python/sdk/src/deepseek_harness/client.py:45`, `initialize` line 154, `session_prompt` line 204, `resume_session` line 230, subscription support at lines 316-326). Lane `rust/python/sdk/src/units/u018b/mod.rs` is only a 7-line re-export module. | Low-level transport/process slice only; high-level SDK parity absent. |
| `rust/crates/vendor/include/src/units/u102a` | Ordered patch validation/composition and owner tracking in `mod.rs` (`read_patch` line 45, `parse_patch` line 56, `compose` line 208). | Oracle `vendor/include/src/patch.ts` has `applyPatches` at line 105 and journal routing/write-back at `routeJournal` line 189; `journal.ts` is a separate oracle file. Lane has no journal routing equivalent. | Partial patch composer; incomplete for runtime profile mutation persistence. |
| `rust/crates/vendor/loader/src/units/u101b` | Native/legacy factory registry and startup activation in `mod.rs` (`NativeFactory` line 17, `Registry` line 39, `activate` line 250, `activate_with` line 261). It waits for services and unwinds required failures. | Oracle loader is a dynamic Loader class (`vendor/loader/src/index.ts:77`) with config diff/group/isolate/entry/tree internals under `vendor/loader/src/config/`. Lane does not implement loader update/diff/reconciliation, HMR tree management, or full isolate semantics. | Startup-activation subset, not a full vendored loader port. |

## Divergence assessment

Verified divergences or absences are mostly **missing oracle surfaces**, not direct contradictions in overlapping algorithms:

1. The lane intentionally replaces parts of the npm/runtime-resolution design with embedded shipped bundle patch data (`profile.rs` `embedded`/`template`, lines 27-45) while retaining filesystem package lookup for nonembedded bundles. This is architecturally different from the oracle's complete runtime-resolution model and must be reconciled explicitly rather than assumed equivalent.
2. The lane's loader is a one-shot startup activator. It is not behaviorally equivalent to the dynamic vendored Loader. Any merge that treats it as a full replacement would drop update, diff, group, isolate, and reconciliation behavior.
3. The lane's Python SDK surface is lower-level than the oracle API. Generic `request`/`notify` transport does not cover the oracle's high-level methods, subscription filtering, or user-question workflow.
4. The Desktop lane implements policy/state machines but not the surrounding Electron shell behavior. It cannot be used as evidence of end-to-end desktop parity.
5. No verified support-versus-lane behavioral diff is possible on this VM: support implementations for `support-app-profiles`, `support-plugin-vendor`, `vm2-desktop-shell`, `vm2-boot-plugin-system`, and `vm2-cordis-runners` are referenced by the ownership report as local-commit worktrees, but those worktrees/objects are absent here. The only accessible facts are ownership metadata and the visible broad-lane branch.

## Merge and reconciliation guidance

1. **Do not merge the lane branch wholesale.** It deletes `rust/migration/shared-support-assignments.json`; that deletion conflicts with the cross-session ownership rules and must be stripped before any integration.
2. **Treat all 29 files listed above as support-owned collision candidates.** The fact that many base files were placeholders does not transfer ownership to the broad lane.
3. **Do not blanket-discard the lane content.** It contains substantive reference implementations in exactly the scopes whose base content was placeholder-only. The correct use is as a donor/reference for the support owners, especially for patch composition, startup activation, environment/profile composition, update-admission control flow, and update/quit state machines.
4. **Reconcile foundation first:** vendor `include`/`loader`, then `app-boot`, then preset/bundle units, then app launchers (`cli`, `web`, desktop-host, desktop). Python SDK can proceed independently. This order matches visible Rust dependencies such as `app-boot/mod.rs` re-exporting vendor loader types and `presets.rs` consuming preset factories.
5. **Review the 16 manifest edits separately.** They are outside implementation `target_scope` directories and encode cross-crate dependency choices. They should not ride along unnoticed in a file-level merge.
6. **Once support outputs are integrated or their objects are available, perform a three-way content merge per overlapping path** using base `origin/gpui-rust-rewrite` (`11b690809265bc02b50f6e292a51bba4e64243bd` in the visible refs), lane head `90d254a557b00b3730e5567374975e2349ba5d28`, and the support-owner head. The current VM cannot perform that content comparison because support heads/objects are unavailable.
7. **Re-run `validate_overlap.py` after any integration refresh.** The ownership snapshot is already stale relative to the lane branch, so the 24-file report in `dsh-ownership-report.json` must not be treated as current.

## Validation performed

- Ran `python3 -m py_compile` only on `validate_overlap.py`.
- Ran `validate_overlap.py`; it completed successfully and regenerated `overlap-report.json` and `overlap-files.csv`.
- No Rust compilation, workspace build, test suite, or git mutation was run.
